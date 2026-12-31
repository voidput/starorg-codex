//! The rules for a plugin's own database (`docs/plans/specs/plugin-sandbox.md` section 22.9):
//! which statement may run, what SQLite may do for it, and how much time it gets. Pure: no
//! SQLite, no file. The service that opens the database is in the app.
//!
//! A statement passes three checks, each alone enough against another file being reached:
//! [`check_statement`] (its first keyword, and that it is one statement), [`allows`] (what
//! SQLite's authorizer asks while it compiles it), and the limits the service sets on the
//! connection. Lists here are of what is allowed; what is not named is refused.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use starorg_plugin_api::wasm::SqlFailClass;

/// Actions waiting for one plugin's database.
pub const DATA_QUEUE: usize = 32;
/// Run time of one `sql`.
pub const SQL_TIME: Duration = Duration::from_millis(250);
/// Run time of one `sql_batch`.
pub const BATCH_TIME: Duration = Duration::from_secs(1);
/// Run time of one `sql_migrate`.
pub const MIGRATE_TIME: Duration = Duration::from_secs(5);
/// Run time of all SQL of one plugin in [`ALL_WINDOW`].
pub const ALL_TIME: Duration = Duration::from_secs(2);
pub const ALL_WINDOW: Duration = Duration::from_secs(10);
/// Writing statements in [`WRITE_WINDOW`], those of a batch one by one.
pub const WRITES: usize = 60;
/// Run time of writing in [`WRITE_WINDOW`].
pub const WRITE_TIME: Duration = Duration::from_secs(3);
pub const WRITE_WINDOW: Duration = Duration::from_secs(60);
/// Run time of writing in a UTC day.
pub const WRITE_TIME_PER_DAY: Duration = Duration::from_secs(600);
/// Under this much free space on the disk nothing is written.
pub const FREE_SPACE_FLOOR: u64 = 4 << 30;

/// What a statement begins with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keyword {
    Select,
    With,
    Values,
    Insert,
    Replace,
    Update,
    Delete,
    Create,
    Drop,
    Alter,
    Reindex,
}

impl Keyword {
    const ALL: [(&'static str, Keyword); 11] = [
        ("select", Keyword::Select),
        ("with", Keyword::With),
        ("values", Keyword::Values),
        ("insert", Keyword::Insert),
        ("replace", Keyword::Replace),
        ("update", Keyword::Update),
        ("delete", Keyword::Delete),
        ("create", Keyword::Create),
        ("drop", Keyword::Drop),
        ("alter", Keyword::Alter),
        ("reindex", Keyword::Reindex),
    ];

    /// It changes tables, not rows.
    pub fn is_schema(self) -> bool {
        matches!(
            self,
            Keyword::Create | Keyword::Drop | Keyword::Alter | Keyword::Reindex
        )
    }

    pub fn phase(self) -> Phase {
        match self {
            Keyword::Alter => Phase::Alter,
            k if k.is_schema() => Phase::Schema,
            _ => Phase::Rows,
        }
    }
}

/// The place after the token that begins at `at`: white space, a comment, something quoted, or
/// one other character. As SQLite reads them; an unclosed one goes to the end.
fn token_end(s: &[u8], at: usize) -> (usize, bool) {
    let find = |from: usize, end: &[u8]| {
        let rest = s.get(from..).unwrap_or_default();
        let found = rest.windows(end.len()).position(|w| w == end);
        found.map_or(s.len(), |i| from + i + end.len())
    };
    match (s[at], s.get(at + 1)) {
        (b'\t'..=b'\r' | b' ', _) => (at + 1, true),
        (b'-', Some(b'-')) => (find(at + 2, b"\n"), true),
        // `/*/` does not close itself.
        (b'/', Some(b'*')) => (find(at + 2, b"*/"), true),
        // A doubled quote ends one string and begins the next, which comes to the same.
        (q @ (b'\'' | b'"' | b'`'), _) => (find(at + 1, &[q]), false),
        (b'[', _) => (find(at + 1, b"]"), false),
        _ => (at + 1, false),
    }
}

/// The place of the first byte from `at` on that is neither white space nor a comment.
fn skip_space(s: &[u8], mut at: usize) -> usize {
    while at < s.len() {
        match token_end(s, at) {
            (end, true) => at = end,
            _ => break,
        }
    }
    at
}

/// The first of the three checks: one statement, and one a plugin may send. The refusals of
/// `PRAGMA`, `ATTACH`, `VACUUM`, `BEGIN`, `EXPLAIN` and all others are here.
pub fn check_statement(sql: &str) -> Result<Keyword, SqlFailClass> {
    let s = sql.as_bytes();
    // SQLite would end the text there.
    if s.contains(&0) {
        return Err(SqlFailClass::Syntax);
    }
    let start = skip_space(s, 0);
    let word = s[start..].iter().take_while(|b| b.is_ascii_alphabetic());
    let word = &s[start..start + word.count()];
    let keyword = Keyword::ALL
        .iter()
        .find(|(name, _)| name.as_bytes().eq_ignore_ascii_case(word))
        .map(|(_, k)| *k)
        .ok_or(if start == s.len() {
            SqlFailClass::Syntax
        } else {
            SqlFailClass::Denied
        })?;
    let mut at = start;
    while at < s.len() && s[at] != b';' {
        at = token_end(s, at).0;
    }
    while at < s.len() && s[at] == b';' {
        at = skip_space(s, at + 1);
    }
    if at < s.len() {
        return Err(SqlFailClass::Denied);
    }
    Ok(keyword)
}

/// Whose statement the authorizer is asked about. Set by the service before it compiles one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The host's own, a fixed text.
    Host,
    /// A plugin's, on rows.
    Rows,
    /// A plugin's `CREATE`, `DROP` or `REINDEX`: SQLite writes its own tables for it.
    Schema,
    /// A plugin's `ALTER`: SQLite runs statements of its own for it, with functions that no
    /// other statement can call, and looks at the (empty) temp schema too.
    Alter,
}

/// What SQLite is about to do, without SQLite's types. A name is as the statement wrote it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act<'a> {
    /// Attach, detach, a pragma, a transaction, a savepoint, anything temporary, a trigger, a
    /// virtual table, a view, `ANALYZE`, or something this app does not know.
    Never,
    /// Compiling a `SELECT`, or a recursive one.
    Select,
    Read(&'a str),
    /// `INSERT`, `UPDATE` or `DELETE`.
    Write(&'a str),
    /// A table or an index is made, dropped or altered.
    Define(&'a str),
    Reindex,
    Function(&'a str),
}

/// SQLite's own tables that `CREATE`, `DROP` and `ALTER` change on their own.
const SCHEMA_TABLES: &[&str] = &["sqlite_master", "sqlite_schema", "sqlite_sequence"];
const TEMP_SCHEMA: &[&str] = &["sqlite_temp_master", "sqlite_temp_schema"];

/// Tables that are no table: SQLite's modules, by the names the pinned version has, and those
/// other builds of it have. `sqlite_` and `pragma_` names are refused by their beginning. A test
/// in the app holds this list to what the linked library reports.
pub const DENIED_TABLES: &[&str] = &[
    "bytecode",
    "carray",
    "completion",
    "dbstat",
    "fts3",
    "fts3tokenize",
    "fts4",
    "fts4aux",
    "fts5",
    "fts5vocab",
    "generate_series",
    "geopoly",
    "jsonb_each",
    "jsonb_tree",
    "rtree",
    "rtree_i32",
    "tables_used",
];

/// SQLite's own functions behind `ALTER`; it refuses them to every other statement itself.
const ALTER_FUNCTIONS: &[&str] = &[
    "sqlite_add_constraint",
    "sqlite_drop_column",
    "sqlite_drop_constraint",
    "sqlite_fail",
    "sqlite_find_constraint",
    "sqlite_rename_column",
    "sqlite_rename_quotefix",
    "sqlite_rename_table",
    "sqlite_rename_test",
];

/// Every function a plugin's statement may call, sorted. `LIKE`, `GLOB` and `->` are functions
/// to SQLite.
pub const FUNCTIONS: &[&str] = &[
    "->",
    "->>",
    "abs",
    "avg",
    "changes",
    "char",
    "coalesce",
    "concat",
    "concat_ws",
    "count",
    "cume_dist",
    "current_date",
    "current_time",
    "current_timestamp",
    "date",
    "datetime",
    "dense_rank",
    "first_value",
    "format",
    "glob",
    "group_concat",
    "hex",
    "if",
    "ifnull",
    "iif",
    "json",
    "json_array",
    "json_array_insert",
    "json_array_length",
    "json_error_position",
    "json_extract",
    "json_group_array",
    "json_group_object",
    "json_insert",
    "json_object",
    "json_pretty",
    "json_quote",
    "json_remove",
    "json_replace",
    "json_set",
    "json_type",
    "json_valid",
    "jsonb",
    "jsonb_array",
    "jsonb_array_insert",
    "jsonb_extract",
    "jsonb_group_array",
    "jsonb_group_object",
    "jsonb_insert",
    "jsonb_object",
    "jsonb_remove",
    "jsonb_replace",
    "jsonb_set",
    "julianday",
    "lag",
    "last_insert_rowid",
    "last_value",
    "lead",
    "length",
    "like",
    "likelihood",
    "likely",
    "lower",
    "max",
    "min",
    "nth_value",
    "ntile",
    "nullif",
    "octet_length",
    "percent_rank",
    "printf",
    "quote",
    "random",
    "randomblob",
    "rank",
    "round",
    "row_number",
    "sign",
    "soundex",
    "strftime",
    "string_agg",
    "substr",
    "substring",
    "sum",
    "time",
    "timediff",
    "total",
    "total_changes",
    "typeof",
    "unicode",
    "unistr",
    "unistr_quote",
    "unixepoch",
    "unlikely",
    "upper",
    "zeroblob",
];

/// The functions of the pinned version that are refused, sorted. Nothing reads this list but
/// the test that holds it and [`FUNCTIONS`] together to what the linked library reports.
///
/// - `instr`, `replace`, `trim`, `ltrim`, `rtrim`, `unhex`, `json_patch`, `jsonb_patch`: one
///   call takes up to minutes on values of 1 MiB, and no time limit is looked at inside a call.
/// - The rest reaches outside the database, or belongs to the full-text and R-tree modules.
pub const DENIED_FUNCTIONS: &[&str] = &[
    "bm25",
    "fts3_tokenizer",
    "fts5",
    "fts5_get_locale",
    "fts5_insttoken",
    "fts5_locale",
    "fts5_source_id",
    "highlight",
    "instr",
    "json_patch",
    "jsonb_patch",
    "load_extension",
    "ltrim",
    "match",
    "matchinfo",
    "offsets",
    "optimize",
    "replace",
    "rtreecheck",
    "rtreedepth",
    "rtreenode",
    "rtrim",
    "snippet",
    "sqlite_compileoption_get",
    "sqlite_compileoption_used",
    "sqlite_log",
    "sqlite_source_id",
    "sqlite_version",
    "subtype",
    "trim",
    "unhex",
];

fn is_one_of(name: &str, list: &[&str]) -> bool {
    list.iter().any(|n| n.eq_ignore_ascii_case(name))
}

fn begins(name: &str, with: &str) -> bool {
    name.get(..with.len())
        .is_some_and(|b| b.eq_ignore_ascii_case(with))
}

/// The second check: may SQLite do this for the statement of `phase`? `database`: the schema
/// it names, `None` when it names none.
pub fn allows(phase: Phase, act: Act<'_>, database: Option<&str>) -> bool {
    if phase == Phase::Host {
        return true;
    }
    if phase == Phase::Alter && database == Some("temp") {
        return matches!(act, Act::Read(t) | Act::Write(t) if is_one_of(t, TEMP_SCHEMA));
    }
    if database.is_some_and(|d| d != "main") {
        return false;
    }
    let schema = matches!(phase, Phase::Schema | Phase::Alter);
    let plain =
        |t: &str| !begins(t, "sqlite_") && !begins(t, "pragma_") && !is_one_of(t, DENIED_TABLES);
    match act {
        Act::Never => false,
        Act::Select => true,
        Act::Read(t) => {
            // The list of its own tables may be read.
            plain(t) || is_one_of(t, &SCHEMA_TABLES[..2]) || (schema && is_one_of(t, SCHEMA_TABLES))
        }
        Act::Write(t) => plain(t) || (schema && is_one_of(t, SCHEMA_TABLES)),
        // SQLite itself makes `sqlite_autoindex_` for a UNIQUE and `sqlite_sequence` for an
        // AUTOINCREMENT, and refuses such names to the statement.
        Act::Define(t) => {
            schema && (plain(t) || begins(t, "sqlite_autoindex_") || is_one_of(t, SCHEMA_TABLES))
        }
        Act::Reindex => schema,
        Act::Function(f) => {
            is_one_of(f, FUNCTIONS) || (phase == Phase::Alter && is_one_of(f, ALTER_FUNCTIONS))
        }
    }
}

/// How long a plugin wrote on a UTC day: `usage.json` beside its database.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteDay {
    /// Days since 1970, UTC.
    pub day: u64,
    pub write_ms: u64,
}

impl WriteDay {
    /// For a file that is there and does not read.
    pub const fn used_up(day: u64) -> WriteDay {
        WriteDay {
            day,
            write_ms: u64::MAX,
        }
    }

    fn at(self, today: u64) -> WriteDay {
        if self.day < today {
            return WriteDay {
                day: today,
                write_ms: 0,
            };
        }
        // A clock that was set back starts no new day; one that was far ahead costs one day.
        WriteDay {
            day: self.day.min(today + 1),
            ..self
        }
    }
}

#[derive(Debug, Default)]
struct Window(VecDeque<(Instant, Duration)>);

impl Window {
    fn drop_old(&mut self, now: Instant, length: Duration) {
        while (self.0.front()).is_some_and(|(at, _)| now.saturating_duration_since(*at) >= length) {
            self.0.pop_front();
        }
    }

    fn sum(&mut self, now: Instant, length: Duration) -> Duration {
        self.drop_old(now, length);
        self.0.iter().map(|(_, took)| *took).sum()
    }
}

/// The run time of one plugin's SQL. Kept for as long as the app runs, whatever becomes of the
/// plugin; the day's part is also in a file. What is over makes an action `rate_limited` and
/// never fails the plugin: this is the host's time. An action that may begin runs to its own
/// limit.
#[derive(Debug, Default)]
pub struct SqlClock {
    all: Window,
    writing: Window,
    writes: VecDeque<Instant>,
    /// `None`: the file was not read yet.
    day: Option<WriteDay>,
}

impl SqlClock {
    /// What the file said, before the first write. A count this app already holds stays.
    pub fn set_day(&mut self, read: WriteDay) {
        self.day.get_or_insert(read);
    }

    /// For the file.
    pub fn day(&self) -> Option<WriteDay> {
        self.day
    }

    pub fn may_run(&mut self, now: Instant) -> bool {
        self.all.sum(now, ALL_WINDOW) < ALL_TIME
    }

    /// Counts `statements` writes that are about to run, or says that they may not.
    pub fn may_write(&mut self, statements: usize, now: Instant, today: u64) -> bool {
        while self
            .writes
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= WRITE_WINDOW)
        {
            self.writes.pop_front();
        }
        let day = self.day.unwrap_or_default().at(today);
        let ok = self.writes.len() + statements <= WRITES
            && self.writing.sum(now, WRITE_WINDOW) < WRITE_TIME
            && u128::from(day.write_ms) < WRITE_TIME_PER_DAY.as_millis();
        if ok {
            self.writes.extend(std::iter::repeat_n(now, statements));
        }
        ok
    }

    /// An action ended at `now` after `took`.
    pub fn ran(&mut self, took: Duration, wrote: bool, now: Instant, today: u64) {
        self.all.drop_old(now, ALL_WINDOW);
        self.all.0.push_back((now, took));
        if wrote {
            self.writing.drop_old(now, WRITE_WINDOW);
            self.writing.0.push_back((now, took));
            let mut day = self.day.unwrap_or_default().at(today);
            // Rounded up, so that many short ones count too.
            let ms = u64::try_from(took.as_micros().div_ceil(1000)).unwrap_or(u64::MAX);
            day.write_ms = day.write_ms.saturating_add(ms);
            self.day = Some(day);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SqlFailClass as F;

    #[test]
    fn one_statement_with_an_allowed_first_word() {
        for (sql, want) in [
            ("SELECT 1", Keyword::Select),
            (" \t\r\n\u{b}\u{c}select 1", Keyword::Select),
            (
                "-- c\n/* d\n*/ WITH a AS (SELECT 1) SELECT * FROM a",
                Keyword::With,
            ),
            ("/*/ x */values(1)", Keyword::Values),
            (
                "insert into t values (';', \"a;b\", `;`, [;])",
                Keyword::Insert,
            ),
            ("Replace into t values ('it''s; fine')", Keyword::Replace),
            ("UPDATE t SET a = 1 -- ; DROP TABLE t", Keyword::Update),
            ("DELETE FROM t; -- done\n ; /* really */", Keyword::Delete),
            ("CREATE TABLE t(a)", Keyword::Create),
            ("drop table t;;", Keyword::Drop),
            ("ALTER TABLE t ADD b", Keyword::Alter),
            ("REINDEX", Keyword::Reindex),
            // Not a statement SQLite takes, but not another one either.
            ("SELECT 'open ; PRAGMA x", Keyword::Select),
        ] {
            assert_eq!(check_statement(sql), Ok(want), "{sql}");
        }
        for sql in [
            "PRAGMA user_version = 5",
            "/* SELECT */ PRAGMA user_version",
            "-- SELECT\nPRAGMA user_version",
            "/**/pragma user_version",
            "ATTACH 'x' AS y",
            "DETACH y",
            "VACUUM",
            "VACUUM INTO 'x'",
            "BEGIN",
            "COMMIT",
            "END",
            "ROLLBACK",
            "SAVEPOINT a",
            "RELEASE a",
            "ANALYZE",
            "EXPLAIN SELECT 1",
            "\u{feff}SELECT 1",
            "\u{a0}SELECT 1",
            "; SELECT 1",
            "(SELECT 1)",
            "SELECTED",
            "SELECT 1; SELECT 2",
            "SELECT 1;PRAGMA user_version",
            "SELECT 1; /* a */ ; ATTACH 'x' AS y",
            "SELECT ';'; VACUUM",
            "SELECT 'a''' ; VACUUM",
            "SELECT 1 /* ' */ ; VACUUM -- '",
            "SELECT [a']; VACUUM",
        ] {
            assert_eq!(check_statement(sql), Err(F::Denied), "{sql}");
        }
        for sql in ["", "  ", "-- only this", "/* open", "SELECT 1\0; VACUUM"] {
            assert_eq!(check_statement(sql), Err(F::Syntax), "{sql}");
        }
    }

    #[test]
    fn the_authorizers_answers() {
        use Phase::*;
        let main = Some("main");
        for phase in [Rows, Schema, Alter] {
            assert!(!allows(phase, Act::Never, None));
            assert!(allows(phase, Act::Select, None));
            assert!(allows(phase, Act::Read("run"), main));
            assert!(allows(phase, Act::Read("run"), None));
            assert!(allows(phase, Act::Read("JSON_EACH"), None));
            assert!(allows(phase, Act::Read("json_tree"), main));
            assert!(allows(phase, Act::Read("sqlite_master"), main));
            assert!(allows(phase, Act::Function("LIKE"), None));
            for t in [
                "sqlite_stmt",
                "SQLITE_DBPAGE",
                "sqlite_stat1",
                "Pragma_Table_Info",
                "pragma_database_list",
                "dbstat",
                "DBSTAT",
                "fts5vocab",
                "jsonb_each",
            ] {
                assert!(!allows(phase, Act::Read(t), main), "{t}");
                assert!(!allows(phase, Act::Read(t), None), "{t}");
                assert!(!allows(phase, Act::Write(t), main), "{t}");
                assert!(!allows(phase, Act::Define(t), main), "{t}");
            }
            for f in DENIED_FUNCTIONS
                .iter()
                .chain(&["", "made_up", "Load_Extension"])
            {
                assert!(!allows(phase, Act::Function(f), None), "{f}");
            }
            for db in ["temp", "other", "Main"] {
                assert!(!allows(phase, Act::Read("run"), Some(db)));
                assert!(!allows(phase, Act::Write("run"), Some(db)));
                assert!(!allows(phase, Act::Define("run"), Some(db)));
            }
        }
        // SQLite's own tables, only where it writes them itself.
        for t in ["sqlite_master", "sqlite_sequence"] {
            assert!(!allows(Rows, Act::Write(t), main));
            assert!(allows(Schema, Act::Write(t), main));
        }
        assert!(!allows(Rows, Act::Read("sqlite_sequence"), main));
        assert!(!allows(Rows, Act::Define("run"), main));
        assert!(!allows(Rows, Act::Reindex, main));
        let temp = Some("temp");
        assert!(allows(Alter, Act::Read("sqlite_temp_master"), temp));
        assert!(!allows(Schema, Act::Read("sqlite_temp_master"), temp));
        assert!(!allows(Rows, Act::Read("sqlite_temp_master"), temp));
        assert!(allows(Alter, Act::Function("sqlite_rename_table"), None));
        assert!(!allows(Schema, Act::Function("sqlite_rename_table"), None));
        assert!(allows(Host, Act::Never, None));
    }

    #[test]
    fn the_lists_are_sorted_and_apart() {
        for list in [FUNCTIONS, DENIED_FUNCTIONS, DENIED_TABLES, ALTER_FUNCTIONS] {
            assert!(list.windows(2).all(|w| w[0] < w[1]));
        }
        assert!(!DENIED_FUNCTIONS.iter().any(|f| FUNCTIONS.contains(f)));
    }

    #[test]
    fn write_clock() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let ms = Duration::from_millis;
        let mut c = SqlClock::default();
        // 60 statements a minute, a batch by its statements.
        for i in 0..11 {
            assert!(c.may_write(5, t + s(i), 7));
        }
        assert!(!c.may_write(6, t + s(11), 7));
        assert!(c.may_write(5, t + s(11), 7));
        assert!(!c.may_write(1, t + s(59), 7));
        assert!(c.may_write(5, t + s(60), 7));

        // 3 s of writing in 60 s.
        let mut c = SqlClock::default();
        c.ran(ms(2999), true, t, 7);
        assert!(c.may_write(1, t, 7));
        c.ran(ms(1), true, t + s(1), 7);
        assert!(!c.may_write(1, t + s(59), 7));
        assert!(c.may_write(1, t + s(60), 7));

        // All SQL: 2 s in 10 s. Reads do not count as writing.
        let mut c = SqlClock::default();
        c.ran(ms(1999), false, t, 7);
        assert!(c.may_run(t) && c.may_write(1, t, 7));
        c.ran(ms(1), true, t, 7);
        assert!(!c.may_run(t + ms(9999)));
        assert!(c.may_run(t + s(10)));
        assert_eq!(
            c.day(),
            Some(WriteDay {
                day: 7,
                write_ms: 1
            })
        );

        // 600 s a day.
        let mut c = SqlClock::default();
        c.set_day(WriteDay {
            day: 7,
            write_ms: 599_999,
        });
        c.set_day(WriteDay::default());
        assert!(c.may_write(1, t, 7));
        c.ran(Duration::from_micros(1), true, t, 7);
        assert!(!c.may_write(1, t + s(61), 7));
        // A clock set back is no new day; tomorrow is one.
        assert!(!c.may_write(1, t + s(61), 6));
        assert!(c.may_write(1, t + s(61), 8));
        // A day from the far future costs one day at most.
        let mut c = SqlClock::default();
        c.set_day(WriteDay::used_up(900));
        assert!(!c.may_write(1, t, 7));
        c.ran(ms(1), true, t, 7);
        assert!(!c.may_write(1, t, 8));
        assert!(c.may_write(1, t, 9));
    }
}
