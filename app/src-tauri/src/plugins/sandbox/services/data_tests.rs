//! Made-up tables in temp folders. Most tests use the worker's own [`Database`] on their
//! thread; those of the events, the queue and the stop use a real runner.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::json;
use starorg_plugin_api::wasm::Event;
use starorg_plugin_host::sandbox::{MAX_QUEUED_BYTES, Pushed, QUEUE};

use super::super::tests::{ID, Rig, slot};
use super::super::{Services, Start};
use super::*;
use crate::plugins::BackendLink;

const OTHER: &str = "tools.starorg.othertest";
const MIB: u64 = 1 << 20;
/// Runs until it is stopped.
const ENDLESS: &str =
    "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n";

struct Bench {
    db: Database,
    free: Arc<AtomicU64>,
    said: Option<StartData>,
}

impl Bench {
    fn new(data: &Path) -> Bench {
        Bench::with(data, ID, MIB, 3)
    }

    fn with(data: &Path, id: &str, limit: u64, schema: u32) -> Bench {
        let free = Arc::new(AtomicU64::new(FREE_SPACE_FLOOR));
        let f = free.clone();
        // A new path each time would not matter; the wait of 10 s would.
        let read = move |_: &Path| Some(f.load(Ordering::SeqCst));
        let home = DataHome {
            data: data.into(),
            id: PluginId::parse(id).unwrap(),
            clock: Arc::default(),
            free: Arc::new(FreeSpace::with(data.into(), Box::new(read))),
        };
        let mut db = Database::new(home, DataStart { limit, schema }, Arc::default()).unwrap();
        let said = db.open_first();
        Bench { db, free, said }
    }

    /// The clocks are for their own tests.
    fn act(&mut self, action: &Action) -> Result<Answer, Failed> {
        *lock(&self.db.home.clock) = SqlClock::default();
        self.db.act(action)
    }

    fn sql(&mut self, sql: &str, params: Json) -> Result<Json, SqlFailClass> {
        match self.act(&one(sql, params)) {
            Ok(Answer::Rows(r)) => {
                let rows: Json = serde_json::from_str(&r.body).unwrap();
                assert_eq!(rows.as_array().unwrap().len(), r.count as usize);
                Ok(rows)
            }
            Ok(Answer::Done { changes, last_id }) => Ok(json!({"n": changes, "id": last_id})),
            Err(f) => Err(f.class),
        }
    }

    /// A loaded machine can use up a statement's time; nothing of it is kept then, so it is
    /// tried again.
    fn ok(&mut self, sql: &str) -> Json {
        for _ in 0..20 {
            match self.sql(sql, json!([])) {
                Err(SqlFailClass::Timeout) => {}
                other => return other.unwrap_or_else(|c| panic!("{c:?}: {sql}")),
            }
        }
        panic!("no time for {sql}")
    }

    fn class(&mut self, sql: &str) -> SqlFailClass {
        self.sql(sql, json!([])).expect_err(sql)
    }

    fn conn(&self) -> &Connection {
        self.db.conn.as_ref().unwrap()
    }

    fn state(&self) -> DatabaseState {
        self.said.unwrap().state
    }
}

fn one(sql: &str, params: Json) -> Action {
    let Json::Array(params) = params else {
        panic!("a list")
    };
    Action::Sql {
        id: 1,
        sql: Opaque(sql.into()),
        params: Opaque(params),
    }
}

fn statements(list: &[&str]) -> Vec<SqlStatement> {
    let one = |s: &&str| SqlStatement {
        sql: Opaque(s.to_string()),
        params: Opaque(Vec::new()),
    };
    list.iter().map(one).collect()
}

fn batch(list: &[&str]) -> Action {
    Action::SqlBatch {
        id: 2,
        statements: statements(list),
    }
}

fn migrate(from: u32, to: u32, list: &[&str]) -> Action {
    Action::SqlMigrate {
        id: 3,
        from,
        to,
        statements: statements(list),
    }
}

fn failed(r: Result<Answer, Failed>) -> (SqlFailClass, Option<u32>) {
    let f = r.err().expect("it is refused");
    (f.class, f.at)
}

fn folder(data: &Path, id: &str) -> PathBuf {
    data.join("plugins/data").join(id)
}

fn names(dir: &Path) -> BTreeSet<String> {
    let list = std::fs::read_dir(dir).unwrap();
    list.map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn file(data: &Path) -> PathBuf {
    folder(data, ID).join("data.db")
}

/// The file as another program would open it: no authorizer, no limit.
fn raw(path: &Path) -> Connection {
    Connection::open(path).unwrap()
}

// --- One file, the host's ------------------------------------------------------------------------

#[test]
fn one_file_per_id() {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Bench::new(dir.path());
    let mut b = Bench::with(dir.path(), OTHER, MIB, 3);
    assert_eq!(a.state(), DatabaseState::New);
    a.ok("CREATE TABLE run(id INTEGER PRIMARY KEY, kind TEXT)");
    assert_eq!(
        a.ok("INSERT INTO run(kind) VALUES ('cargo')"),
        json!({"n": 1, "id": 1})
    );
    assert_eq!(b.class("SELECT * FROM run"), SqlFailClass::Syntax);
    assert_eq!(b.ok("SELECT count(*) FROM sqlite_schema"), json!([[0]]));
    assert!(file(dir.path()).is_file());
    assert_eq!(names(&dir.path().join("plugins/data")).len(), 2);
    drop(a);
    let mut a = Bench::new(dir.path());
    let said = a.said.unwrap();
    assert_eq!(
        (said.state, said.schema, said.limit),
        (DatabaseState::Ok, 0, MIB)
    );
    assert!(said.used > 0);
    assert_eq!(a.ok("SELECT kind FROM run"), json!([["cargo"]]));
}

#[test]
fn path_is_the_hosts() {
    let dir = tempfile::tempdir().unwrap();
    let place = file(dir.path());
    drop(Bench::new(dir.path()));
    // A folder where the file belongs.
    let _ = std::fs::remove_file(&place);
    std::fs::create_dir(&place).unwrap();
    assert_eq!(Bench::new(dir.path()).said, None);
    std::fs::remove_dir(&place).unwrap();

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let away = tempfile::tempdir().unwrap();
        let target = away.path().join("other.db");
        raw(&target).execute_batch("CREATE TABLE t(a)").unwrap();
        let before = std::fs::read(&target).unwrap();
        for link in [
            place.clone(),
            folder(dir.path(), ID).join("data.db-journal"),
        ] {
            symlink(&target, &link).unwrap();
            let mut b = Bench::new(dir.path());
            assert_eq!(b.said, None);
            assert_eq!(b.class("CREATE TABLE u(a)"), SqlFailClass::Io);
            std::fs::remove_file(&link).unwrap();
        }
        std::fs::remove_dir_all(folder(dir.path(), ID)).unwrap();
        symlink(away.path(), folder(dir.path(), ID)).unwrap();
        assert_eq!(Bench::new(dir.path()).said, None);
        assert_eq!(std::fs::read(&target).unwrap(), before);
        assert_eq!(names(away.path()).len(), 1);
        // The app's own data folder may be behind one.
        let real = tempfile::tempdir().unwrap();
        let link = away.path().join("data");
        symlink(real.path(), &link).unwrap();
        assert_eq!(Bench::new(&link).state(), DatabaseState::New);
    }
}

/// SQLite reads a write-ahead log that lies beside the file, whatever mode the file is in.
#[test]
fn a_planted_log_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    drop(b);
    for n in ["data.db-wal", "data.db-shm"] {
        std::fs::write(folder(dir.path(), ID).join(n), "planted").unwrap();
    }
    let mut b = Bench::new(dir.path());
    b.ok("INSERT INTO t VALUES (1)");
    assert!(
        !names(&folder(dir.path(), ID))
            .iter()
            .any(|n| n.ends_with("wal") || n.ends_with("shm"))
    );
    drop(b);
    // And a file that wants one is no file of the host's.
    let mode: String = raw(&file(dir.path()))
        .query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    assert_eq!(Bench::new(dir.path()).state(), DatabaseState::Damaged);
}

// --- The checks ----------------------------------------------------------------------------------

/// Each of the three checks refuses alone.
#[test]
fn attach_detach_pragma_vacuum_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let away = tempfile::tempdir().unwrap();
    let into = away.path().join("copy.db");
    let into = into.to_str().unwrap();
    let attach = [
        format!("ATTACH '{into}' AS x"),
        "ATTACH '' AS x".into(),
        "VACUUM".into(),
        format!("VACUUM INTO '{into}'"),
    ];
    let other = [
        "DETACH main",
        "PRAGMA user_version = 5",
        "PRAGMA user_version",
        "PRAGMA writable_schema = ON",
        "PRAGMA temp_store_directory = '/'",
        "PRAGMA journal_mode = WAL",
        "BEGIN",
        "SAVEPOINT a",
        "ANALYZE",
    ];
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    let all = || attach.iter().map(String::as_str).chain(other);
    // 1: the first keyword.
    for sql in all() {
        assert_eq!(
            rules::check_statement(sql),
            Err(SqlFailClass::Denied),
            "{sql}"
        );
        assert_eq!(b.class(sql), SqlFailClass::Denied, "{sql}");
    }
    // 2: the authorizer, in every phase of a plugin, without the limit.
    b.conn()
        .set_limit(Limit::SQLITE_LIMIT_ATTACHED, 10)
        .unwrap();
    for phase in [Phase::Rows, Phase::Schema, Phase::Alter] {
        b.db.signals.set_phase(phase);
        for sql in all() {
            b.db.signals.refused.store(false, Ordering::SeqCst);
            let e = b.conn().execute_batch(sql).expect_err(sql);
            assert_eq!(b.db.class(&e), SqlFailClass::Denied, "{sql}");
        }
    }
    // 3: the limit, without the authorizer. It is for what attaches, and only for that.
    (b.db.conn.as_mut().unwrap())
        .authorizer(None::<fn(AuthContext<'_>) -> Authorization>)
        .unwrap();
    b.conn().set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0).unwrap();
    for sql in &attach {
        b.conn().execute_batch(sql).expect_err(sql);
    }
    assert!(names(away.path()).is_empty());
    assert_eq!(
        names(&folder(dir.path(), ID)),
        ["data.db", "data.db-journal"].map(String::from).into()
    );
    // With neither it works, so the test shows something.
    b.conn()
        .set_limit(Limit::SQLITE_LIMIT_ATTACHED, 10)
        .unwrap();
    b.conn().execute_batch(&attach[3]).unwrap();
    assert_eq!(names(away.path()).len(), 1);
}

#[test]
fn no_other_file_is_ever_opened() {
    let dir = tempfile::tempdir().unwrap();
    let away = tempfile::tempdir().unwrap();
    let x = away.path().join("x.db").to_str().unwrap().to_string();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    let mut list: Vec<String> = [
        "CREATE VIEW v AS SELECT * FROM pragma_database_list",
        "CREATE VIEW w AS SELECT load_extension('x') AS a",
        "SELECT * FROM pragma_database_list",
        "SELECT * FROM Pragma_Table_Info('t')",
        "SELECT 1 FROM pragma_table_info('t')",
        "SELECT * FROM t, pragma_function_list",
        "SELECT * FROM dbstat",
        "SELECT * FROM jsonb_each('[1]')",
        "SELECT load_extension('x')",
        "SELECT load_extension('x', 'y')",
        "SELECT fts3_tokenizer('simple')",
        "SELECT sqlite_compileoption_get(1)",
        "INSERT INTO t VALUES (load_extension('x'))",
        "CREATE TABLE u(a DEFAULT (load_extension('x')), b); INSERT INTO u(b) VALUES (1)",
        "CREATE TEMP TABLE u(a)",
        "CREATE TABLE temp.u(a)",
        "CREATE TEMP VIEW u AS SELECT 1",
        "CREATE TEMP TRIGGER u AFTER INSERT ON t BEGIN SELECT 1; END",
        "CREATE TRIGGER u AFTER INSERT ON t BEGIN DELETE FROM t; END",
        "INSERT INTO sqlite_sequence VALUES (1, 2)",
        "DELETE FROM sqlite_schema",
        "SELECT 1; PRAGMA user_version",
        "/* SELECT */ PRAGMA user_version",
        "-- SELECT\nATTACH 'x' AS y",
        "EXPLAIN SELECT 1",
    ]
    .map(String::from)
    .into();
    for path in [
        x.clone(),
        format!("file:{x}?mode=rwc"),
        String::new(),
        ":memory:".into(),
    ] {
        list.push(format!("ATTACH '{path}' AS x"));
        list.push(format!("VACUUM INTO '{path}'"));
    }
    for m in modules() {
        list.push(format!("CREATE VIRTUAL TABLE vt USING {m}(a, b, c)"));
    }
    for sql in &list {
        // SQLite's own tables it protects itself, before the authorizer is asked.
        let class = b.class(sql);
        let own = (sql.contains("sqlite_sequence") || sql.contains("FROM sqlite_schema"))
            && class == SqlFailClass::Syntax;
        assert!(class == SqlFailClass::Denied || own, "{class:?}: {sql}");
    }
    // Not in this build of SQLite, and refused by name if they ever are.
    for t in ["sqlite_dbpage", "sqlite_stmt", "bytecode('SELECT 1')"] {
        let class = b.class(&format!("SELECT * FROM {t}"));
        assert!(matches!(class, SqlFailClass::Syntax | SqlFailClass::Denied));
    }
    assert!(names(away.path()).is_empty());
    assert_eq!(
        names(&folder(dir.path(), ID)),
        ["data.db", "data.db-journal"].map(String::from).into()
    );
    assert_eq!(names(dir.path()).len(), 1);
}

fn modules() -> Vec<String> {
    let c = Connection::open_in_memory().unwrap();
    let mut s = c.prepare("SELECT name FROM pragma_module_list").unwrap();
    let names = s.query_map([], |r| r.get(0)).unwrap();
    names.map(Result::unwrap).collect()
}

/// Fails when a new SQLite brings a function or a table nobody has looked at.
#[test]
fn function_allowlist() {
    let c = Connection::open_in_memory().unwrap();
    let mut s = c
        .prepare("SELECT DISTINCT name FROM pragma_function_list")
        .unwrap();
    let there: BTreeSet<String> = (s.query_map([], |r| r.get(0)).unwrap())
        .map(Result::unwrap)
        .collect();
    let known: BTreeSet<String> = (rules::FUNCTIONS.iter().chain(rules::DENIED_FUNCTIONS))
        .map(|f| f.to_string())
        .collect();
    let new: Vec<_> = there.difference(&known).collect();
    let gone: Vec<_> = known.difference(&there).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "new {new:?}, gone {gone:?}"
    );

    let modules = modules();
    assert!(modules.len() > 5);
    for m in modules {
        let known = rules::DENIED_TABLES.contains(&m.as_str());
        assert!(known || m.starts_with("pragma_"), "{m}");
    }

    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    for f in rules::DENIED_FUNCTIONS {
        // By the name; how many arguments it takes is looked at first.
        let class = (0..4)
            .map(|n| b.class(&format!("SELECT {f}({})", vec!["1"; n].join(","))))
            .find(|c| *c == SqlFailClass::Denied);
        assert!(class.is_some() || *f == "match", "{f}");
    }
    assert_eq!(b.class("SELECT 'a' MATCH 'b'"), SqlFailClass::Denied);
    for f in rules::FUNCTIONS {
        // Some take a window, some no brackets; the authorizer lets every one of them through.
        for n in 0..4 {
            for over in ["", " OVER ()"] {
                let args = vec!["1"; n].join(",");
                let got = b.sql(&format!("SELECT {f}({args}){over}"), json!([]));
                assert_ne!(got, Err(SqlFailClass::Denied), "{f}");
            }
        }
    }
    assert_eq!(
        b.ok("SELECT value FROM json_each('[1,2]') UNION ALL SELECT atom FROM json_tree('[3]') WHERE atom"),
        json!([[1], [2], [3]])
    );
    assert_eq!(
        b.ok("SELECT upper('a') || max(1, 2), 'abc' LIKE 'A%'"),
        json!([["A2", 1]])
    );
}

/// What a table or an index calls later is looked at when it is made.
#[test]
fn no_table_or_index_brings_a_refused_function() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE h(a, b)");
    b.ok("CREATE TABLE plain(a, n AS (a + 1))");
    for f in rules::DENIED_FUNCTIONS {
        for n in 0..4 {
            let columns = ["a", "b", "a"][..n].join(", ");
            let (of_row, fixed) = (
                format!("{f}({columns})"),
                format!("{f}({})", ["1"; 3][..n].join(", ")),
            );
            for sql in [
                format!("CREATE TABLE u(a, b, e AS ({of_row}))"),
                format!("CREATE TABLE u(a, b, e AS ({of_row}) STORED)"),
                format!("CREATE TABLE u(a, b, CHECK ({of_row} IS NOT 7))"),
                format!("CREATE TABLE u(a, b, e DEFAULT ({fixed}))"),
                format!("CREATE INDEX i ON h({of_row})"),
                format!("CREATE INDEX i ON h(a) WHERE {of_row} IS NOT 7"),
                format!("CREATE VIEW u AS SELECT {of_row} FROM h"),
                format!("ALTER TABLE h ADD COLUMN e AS ({of_row})"),
                format!("ALTER TABLE h ADD e GENERATED ALWAYS AS (1 + {of_row}) VIRTUAL"),
                format!("ALTER TABLE h ADD COLUMN e AS ({of_row}) STORED"),
                format!("ALTER TABLE h ADD COLUMN e CHECK ({of_row} IS NOT 7)"),
                format!("ALTER TABLE h ADD COLUMN e DEFAULT ({fixed})"),
                format!("ALTER TABLE h ADD CONSTRAINT x CHECK ({of_row} IS NOT 7)"),
            ] {
                let class = b.class(&sql);
                assert!(
                    matches!(class, SqlFailClass::Denied | SqlFailClass::Syntax),
                    "{class:?}: {sql}"
                );
            }
        }
    }
    // By `ALTER` none at all, whatever it calls; nothing of its batch stays.
    let add = "ALTER TABLE h ADD COLUMN e AS (a + 1)";
    assert_eq!(b.class(add), SqlFailClass::Denied);
    let both = migrate(0, 1, &["CREATE TABLE v(a)", add]);
    b.db.started = false;
    assert_eq!(failed(b.act(&both)), (SqlFailClass::Denied, Some(1)));
    let made = "SELECT group_concat(name) FROM sqlite_schema";
    assert_eq!(b.ok(made), json!([["h,plain"]]));
    // A table that has one is altered as any other.
    b.ok("ALTER TABLE plain ADD COLUMN c DEFAULT 4");
    b.ok("ALTER TABLE plain RENAME COLUMN n TO m");
    b.ok("INSERT INTO plain(a) VALUES (1)");
    assert_eq!(b.ok("SELECT * FROM plain"), json!([[1, 2, 4]]));
    b.ok("ALTER TABLE plain DROP COLUMN m");
}

/// Views that name each other twice double at every level, inside the compiler.
#[test]
fn views_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let chain = |i: usize| {
        let below = i - 1;
        format!("CREATE VIEW w{i} AS SELECT x FROM w{below} UNION ALL SELECT x FROM w{below}")
    };
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE w0(x)");
    for i in 1..20 {
        assert_eq!(b.class(&chain(i)), SqlFailClass::Denied);
    }
    drop(b);
    // Nor are those read that something else put into the file.
    let c = raw(&file(dir.path()));
    (1..15).for_each(|i| c.execute_batch(&chain(i)).unwrap());
    drop(c);
    let mut b = Bench::new(dir.path());
    assert_eq!(b.state(), DatabaseState::Ok);
    for sql in ["SELECT x FROM w1", "SELECT count(*) FROM w14"] {
        let class = b.class(sql);
        assert!(
            matches!(class, SqlFailClass::Syntax | SqlFailClass::TooBig),
            "{class:?}"
        );
    }
    assert_eq!(b.class("DROP VIEW w14"), SqlFailClass::Denied);
    b.ok("INSERT INTO w0 VALUES (1)");
}

/// What an ordinary plugin does passes all of them.
#[test]
fn ordinary_schemas_work() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    let first = migrate(
        0,
        1,
        &[
            "CREATE TABLE run(id INTEGER PRIMARY KEY AUTOINCREMENT, kind TEXT NOT NULL UNIQUE, pay REAL CHECK (pay >= 0))",
            "CREATE TABLE part(run INTEGER REFERENCES run(id) ON DELETE CASCADE, n INTEGER, twice AS (n * 2))",
            "CREATE TABLE piece(part INTEGER PRIMARY KEY, run INTEGER REFERENCES run(id) ON DELETE CASCADE) WITHOUT ROWID",
            "CREATE INDEX by_run ON part(run)",
        ],
    );
    assert!(b.act(&first).is_ok());
    b.db.started = false;
    let second = migrate(
        1,
        3,
        &[
            "ALTER TABLE run ADD COLUMN note TEXT",
            "ALTER TABLE run RENAME COLUMN note TO remark",
            "ALTER TABLE part RENAME TO bit",
            "ALTER TABLE run DROP COLUMN remark",
            "CREATE TABLE copy AS SELECT * FROM run",
            "DROP TABLE copy",
            "DROP INDEX by_run",
            "REINDEX",
        ],
    );
    if let Err(f) = b.act(&second) {
        panic!("{f:?}");
    }
    assert_eq!(
        b.ok("INSERT INTO run(kind, pay) VALUES ('a', 1.5), ('b', 2)"),
        json!({"n": 2, "id": 2})
    );
    b.ok("INSERT INTO bit(run, n) VALUES (1, 4), (2, 5)");
    b.ok("INSERT INTO piece VALUES (1, 1)");
    assert_eq!(b.ok("SELECT twice FROM bit WHERE run = 1"), json!([[8]]));
    assert_eq!(
        b.ok("SELECT kind, sum(pay) FROM run GROUP BY kind"),
        json!([["a", 1.5], ["b", 2.0]])
    );
    // The rows a foreign key deletes are not counted, as in SQLite.
    assert_eq!(
        b.ok("DELETE FROM run WHERE id = 1"),
        json!({"n": 1, "id": null})
    );
    assert_eq!(
        b.ok("SELECT (SELECT count(*) FROM bit), (SELECT count(*) FROM piece)"),
        json!([[1, 0]])
    );
    assert_eq!(
        b.ok("INSERT INTO run(kind) VALUES ('c') ON CONFLICT DO UPDATE SET pay = 1 RETURNING id, kind"),
        json!([[3, "c"]])
    );
    assert_eq!(
        b.ok("WITH x AS (SELECT 2 AS i) UPDATE run SET pay = 9 WHERE id IN (SELECT i FROM x)")["n"],
        1
    );
    for (sql, class) in [
        (
            "INSERT INTO run(kind) VALUES ('b')",
            SqlFailClass::Constraint,
        ),
        (
            "INSERT OR ROLLBACK INTO run(kind) VALUES ('b')",
            SqlFailClass::Constraint,
        ),
        (
            "INSERT OR FAIL INTO run(kind) VALUES ('new'), ('b')",
            SqlFailClass::Constraint,
        ),
        ("INSERT INTO bit(run) VALUES (99)", SqlFailClass::Constraint),
        ("SELECT nothing FROM run", SqlFailClass::Syntax),
        ("SELEC 1", SqlFailClass::Denied),
        ("SELECT", SqlFailClass::Syntax),
        // A string in double quotes is a name here.
        ("SELECT \"no such\"", SqlFailClass::Syntax),
        ("SELECT ?1", SqlFailClass::BadValue),
        ("SELECT 9007199254740993", SqlFailClass::BadValue),
        ("SELECT 9e999", SqlFailClass::BadValue),
    ] {
        assert_eq!(b.class(sql), class, "{sql}");
    }
    // `OR FAIL` keeps the rows before the bad one in SQLite; not here.
    assert_eq!(
        b.ok("SELECT count(*) FROM run WHERE kind = 'new'"),
        json!([[0]])
    );
}

// --- Limits --------------------------------------------------------------------------------------

#[test]
fn size_limit_holds() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    let mut n = 0;
    let class = loop {
        match b.sql("INSERT INTO t VALUES (randomblob(100000))", json!([])) {
            Ok(_) => n += 1,
            Err(c) => break c,
        }
        assert!(n < 20);
    };
    assert_eq!((class, n >= 8), (SqlFailClass::Full, true));
    let size = || std::fs::metadata(file(dir.path())).unwrap().len();
    assert!(size() <= MIB);
    assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[n]]));
    // Room again after rows are gone, and the file gets smaller.
    let gone = one("DELETE FROM t", json!([]));
    assert!(b.act(&gone).is_ok());
    let before = size();
    b.db.give_back(&gone);
    assert!(size() < before / 2, "{before} {}", size());
    b.ok("INSERT INTO t VALUES (randomblob(100000))");
    // A smaller limit than what is there: it reads, it does not grow.
    for _ in 0..4 {
        b.ok("INSERT INTO t VALUES (randomblob(100000))");
    }
    drop(b);
    let mut b = Bench::with(dir.path(), ID, 100_000, 3);
    let was = size();
    assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[5]]));
    assert_eq!(
        b.class("INSERT INTO t VALUES (randomblob(100000))"),
        SqlFailClass::Full
    );
    assert_eq!(size(), was);
    drop(b);
    // Raised: it goes on.
    let mut b = Bench::with(dir.path(), ID, 2 * MIB, 3);
    for _ in 0..8 {
        b.ok("INSERT INTO t VALUES (randomblob(100000))");
    }
    assert!(size() > MIB && size() <= 2 * MIB);
}

/// The journal holds each old page once, with 8 bytes and some headers: 1 % more at most.
#[test]
fn journal_never_passes_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::with(dir.path(), ID, 8 * MIB, 3);
    b.ok("CREATE TABLE t(a)");
    for _ in 0..12 {
        b.ok("INSERT INTO t VALUES (randomblob(500000))");
    }
    b.db.signals.set_phase(Phase::Host);
    b.conn()
        .execute_batch(
            "BEGIN; UPDATE t SET a = randomblob(500000); UPDATE t SET a = randomblob(500000)",
        )
        .unwrap();
    let len = |n: &str| {
        std::fs::metadata(folder(dir.path(), ID).join(n))
            .unwrap()
            .len()
    };
    let (data, journal) = (len("data.db"), len("data.db-journal"));
    assert!(journal > data / 2, "{journal} {data}");
    assert!(journal <= data + data / 100, "{journal} {data}");
    b.conn().execute_batch("ROLLBACK").unwrap();
    assert_eq!(len("data.db-journal"), 0);
}

#[test]
fn sizes_are_limited() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::with(dir.path(), ID, 8 * MIB, 3);
    b.ok("CREATE TABLE t(a)");
    let big = "x".repeat(MIB as usize + 1);
    assert_eq!(
        b.sql("INSERT INTO t VALUES (?1)", json!([big])),
        Err(SqlFailClass::TooBig)
    );
    let long = format!("SELECT '{}'", "x".repeat(MAX_SQL));
    assert_eq!(b.class(&long), SqlFailClass::TooBig);
    let many = Json::Array(vec![json!(1); MAX_SQL_PARAMS + 1]);
    assert_eq!(b.sql("SELECT 1", many), Err(SqlFailClass::TooBig));
    assert!(b.class("SELECT ?65") != SqlFailClass::Io);
    let columns = vec!["1"; MAX_SQL_COLUMNS + 1].join(",");
    for sql in [
        format!("SELECT {columns}"),
        format!("SELECT {}1{}", "(".repeat(200), ")".repeat(200)),
        vec!["SELECT 1"; 20].join(" UNION ALL "),
        "SELECT zeroblob(1048577)".into(),
        format!("SELECT 'a' LIKE '{}'", "%a".repeat(200)),
    ] {
        let class = b.class(&sql);
        assert!(
            matches!(class, SqlFailClass::TooBig | SqlFailClass::Syntax),
            "{class:?}"
        );
    }
    // Tables without end: refused some time, and the file is a good one still.
    let mut class = None;
    for i in 0..400 {
        if let Err(c) = b.sql(&format!("CREATE TABLE t{i}(a)"), json!([])) {
            class = Some(c);
            break;
        }
    }
    assert_eq!(class, Some(SqlFailClass::TooBig));
    b.ok("INSERT INTO t VALUES (1)");
    drop(b);
    assert_eq!(
        Bench::with(dir.path(), ID, 8 * MIB, 3).state(),
        DatabaseState::Ok
    );
}

#[test]
fn disk_low_refuses_writes() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    drop(b);
    let mut b = Bench::new(dir.path());
    b.free.store(FREE_SPACE_FLOOR - 1, Ordering::SeqCst);
    let before = std::fs::read(file(dir.path())).unwrap();
    assert_eq!(b.class("INSERT INTO t VALUES (1)"), SqlFailClass::DiskLow);
    assert_eq!(
        failed(b.act(&batch(&["DELETE FROM t", "DROP TABLE t"]))),
        (SqlFailClass::DiskLow, None)
    );
    assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[0]]));
    assert_eq!(std::fs::read(file(dir.path())).unwrap(), before);
}

#[test]
fn slow_statement_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    let began = Instant::now();
    assert_eq!(b.class(ENDLESS), SqlFailClass::Timeout);
    let took = began.elapsed();
    assert!(
        took >= rules::SQL_TIME && took < Duration::from_secs(5),
        "{took:?}"
    );
    let write = "INSERT INTO t WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n";
    let slow = b.act(&batch(&["INSERT INTO t VALUES (1)", write]));
    let f = failed(slow);
    assert!(
        matches!(f.0, SqlFailClass::Timeout | SqlFailClass::Full),
        "{f:?}"
    );
    assert_eq!(f.1, Some(1));
    assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[0]]));
    // Large values make each step slow, and it still ends.
    let heavy = "WITH RECURSIVE n(i, j) AS (SELECT 1, json_group_array(x) FROM (WITH RECURSIVE m(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM m WHERE x < 30000) SELECT x FROM m) UNION ALL SELECT i + 1, json_set(j, '$[29000]', i) FROM n) SELECT max(i) FROM n";
    let began = Instant::now();
    assert_eq!(b.class(heavy), SqlFailClass::Timeout);
    assert!(began.elapsed() < Duration::from_secs(5));
}

/// The second way to stop one: SQLite looks at an interrupt where it asks no progress handler.
#[test]
fn one_long_step_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    drop(Bench::with(dir.path(), ID, 256 * MIB, 3));
    let long =
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 30000000) SELECT";
    raw(&file(dir.path()))
        .execute_batch(
            "CREATE TABLE t(a); INSERT INTO t WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 30000) SELECT zeroblob(3000) FROM n",
        )
        .unwrap();
    let mut b = Bench::with(dir.path(), ID, 256 * MIB, 3);
    assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[30000]]));
    (b.db.conn.as_mut().unwrap())
        .progress_handler(0, None::<fn() -> bool>)
        .unwrap();
    let began = Instant::now();
    assert_eq!(
        b.class(&format!("{long} count(*) FROM n")),
        SqlFailClass::Timeout
    );
    assert!(began.elapsed() >= rules::SQL_TIME);
    // A write is rolled back, and that is not interrupted.
    let write = batch(&[
        "DELETE FROM t WHERE rowid < 9",
        &format!("INSERT INTO t {long} 1 FROM n"),
    ]);
    let f = failed(b.act(&write));
    assert_eq!(f, (SqlFailClass::Timeout, Some(1)));
    assert!(b.conn().is_autocommit());
    // The count is some milliseconds, all one step. The time is over before it begins; a busy PC
    // may still run the other thread too late.
    let stopped = (0..50).any(|_| {
        b.db.signals.set_deadline(Some(Instant::now()));
        b.db.watch.look();
        let got = b.db.one("SELECT count(*) FROM t", &[], &mut false);
        b.db.signals.set_deadline(None);
        got.is_err_and(|f| f.class == SqlFailClass::Timeout)
    });
    assert!(stopped);
    assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[30000]]));
}

/// The numbers are written out here: [`set_limits`] may never have smaller ones.
#[test]
fn stored_tables_at_the_limits_open() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::with(dir.path(), ID, 8 * MIB, 3);
    let columns = |n: usize| {
        (0..n)
            .map(|i| format!("c{i}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    b.ok(&format!("CREATE TABLE wide({})", columns(64)));
    let long = "CREATE TABLE long(a /**/)";
    let long = long.replace("/**/", &format!("/*{}*/", "x".repeat(8000 - long.len())));
    // SQLite writes the text into its own list with a statement, which must fit as well.
    assert_eq!((long.len(), MAX_SQL), (8000, 8192));
    assert_eq!(b.sql(&long, json!([])), Ok(json!({"n": 0, "id": null})));
    b.ok(&format!(
        "CREATE TABLE deep(a CHECK (a{} > 0))",
        " + 1".repeat(62)
    ));
    b.ok(&format!(
        "CREATE TABLE args(a CHECK (max({}) > 0))",
        ["a"; 16].join(", ")
    ));
    b.ok(&format!("CREATE INDEX many ON wide({})", columns(64)));
    drop(b);
    let c = raw(&file(dir.path()));
    let more = (0..250).map(|i| format!("CREATE TABLE t{i}(a);"));
    c.execute_batch(&format!("BEGIN; {} COMMIT", more.collect::<String>()))
        .unwrap();
    drop(c);
    let mut b = Bench::with(dir.path(), ID, 8 * MIB, 3);
    assert_eq!(b.state(), DatabaseState::Ok);
    for t in ["wide", "long", "deep", "args", "t249"] {
        assert_eq!(b.ok(&format!("SELECT count(*) FROM {t}")), json!([[0]]));
    }
}

#[test]
fn write_clock() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    *lock(&b.db.home.clock) = SqlClock::default();
    let insert = one("INSERT INTO t VALUES (1)", json!([]));
    let mut done = 0;
    let class = loop {
        match b.db.act(&insert) {
            Ok(_) => done += 1,
            Err(f) => break f.class,
        }
    };
    assert_eq!(class, SqlFailClass::RateLimited);
    // Fewer when this PC took 2 s for them.
    assert!((1..=rules::WRITES).contains(&done), "{done}");
    // All SQL: 2 s in 10 s. The plugin goes on.
    *lock(&b.db.home.clock) = SqlClock::default();
    let endless = one(ENDLESS, json!([]));
    let mut slow = 0;
    while failed(b.db.act(&endless)).0 == SqlFailClass::Timeout {
        slow += 1;
    }
    assert!((1..=8).contains(&slow), "{slow}");
    assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[done]]));
}

#[test]
fn write_clock_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    b.db.save_usage();
    let usage = folder(dir.path(), ID).join("usage.json");
    let read = || -> Json { serde_json::from_slice(&std::fs::read(&usage).unwrap()).unwrap() };
    assert_eq!(read()["day"], today());
    assert!(read()["write_ms"].as_u64().unwrap() > 0);
    assert_eq!(b.db.usage_due(), None);
    drop(b);
    let insert = one("INSERT INTO t VALUES (1)", json!([]));
    let full = json!({"day": today(), "write_ms": 600_000}).to_string();
    for (text, ok) in [
        (full.as_str(), false),
        ("damaged", false),
        ("", false),
        (r#"{"day": 5, "write_ms": 600000}"#, true),
    ] {
        std::fs::write(&usage, text).unwrap();
        let mut b = Bench::new(dir.path());
        assert_eq!(b.db.act(&insert).is_ok(), ok, "{text}");
        assert!(b.db.act(&one("SELECT 1", json!([]))).is_ok());
    }
    std::fs::remove_file(&usage).unwrap();
    assert!(Bench::new(dir.path()).db.act(&insert).is_ok());
}

// --- Answers -------------------------------------------------------------------------------------

#[test]
fn rows_are_paged() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::with(dir.path(), ID, 8 * MIB, 3);
    let rows = |b: &mut Bench, sql: &str| match b.act(&one(sql, json!([]))) {
        Ok(Answer::Rows(r)) => r,
        _ => panic!("{sql}"),
    };
    let count = |n: u32| {
        format!(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < {n}) SELECT i FROM n"
        )
    };
    let r = rows(&mut b, &count(500));
    assert_eq!((r.count, r.truncated), (500, false));
    let r = rows(&mut b, &count(501));
    assert_eq!((r.count, r.truncated), (500, true));
    assert!(r.body.starts_with("[[1],[2]") && r.body.ends_with(",[500]]"));
    // By size: whole rows only.
    let wide = format!("SELECT i, hex(zeroblob(25000)) FROM ({})", count(10));
    let r = rows(&mut b, &wide);
    assert_eq!((r.count, r.truncated), (5, true));
    assert!(r.body.len() <= MAX_SQL_BODY);
    let all: Vec<Vec<Json>> = serde_json::from_str(&r.body).unwrap();
    assert_eq!((all.len(), all[4][0].clone()), (5, json!(5)));
    assert_eq!(
        b.class("SELECT hex(zeroblob(200000))"),
        SqlFailClass::TooBig
    );
    let r = rows(&mut b, "SELECT 1 AS a, 2 AS a WHERE 0");
    assert_eq!((r.count, r.body.as_str(), r.columns.len()), (0, "[]", 2));
    // One that writes runs to its end, whatever is shown of it.
    b.ok("CREATE TABLE t(a)");
    let r = rows(&mut b, &format!("INSERT INTO t {} RETURNING a", count(700)));
    assert_eq!((r.count, r.truncated), (500, true));
    assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[700]]));
}

#[test]
fn values_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::with(dir.path(), ID, 8 * MIB, 3);
    b.ok("CREATE TABLE t(a)");
    let limit = MAX_SQL_INTEGER;
    for v in [
        json!(null),
        json!(0),
        json!(limit),
        json!(-limit),
        json!(1.5),
        json!(-0.25),
        json!(3.0),
        json!(1e300),
        json!(""),
        json!("a \"quoted\"\n\u{0}\u{e9}\u{1f680}\u{2028}"),
        json!({"b64": ""}),
        json!({"b64": "AAEC/w=="}),
    ] {
        b.ok("DELETE FROM t");
        b.sql("INSERT INTO t VALUES (?1)", json!([v])).unwrap();
        assert_eq!(b.ok("SELECT a FROM t"), json!([[v]]));
    }
    for v in [
        json!(limit + 1),
        json!(-limit - 1),
        json!(u64::MAX),
        json!(true),
        json!([1]),
        json!({}),
        json!({"b64": "?"}),
        json!({"b64": 1}),
        json!({"b64": "", "x": 1}),
    ] {
        assert_eq!(
            b.sql("SELECT ?1", json!([v])),
            Err(SqlFailClass::BadValue),
            "{v}"
        );
    }
    assert_eq!(b.sql("SELECT 1", json!([1])), Err(SqlFailClass::BadValue));
    // Bytes that are no text, put there as text.
    assert_eq!(
        b.class("SELECT CAST(x'ff' AS TEXT)"),
        SqlFailClass::BadValue
    );
    // A megabyte goes in, and is read in parts.
    b.ok("DELETE FROM t");
    b.sql("INSERT INTO t VALUES (?1)", json!(["y".repeat(1_000_000)]))
        .unwrap();
    assert_eq!(
        b.ok("SELECT length(a), substr(a, 999999) FROM t"),
        json!([[1_000_000, "yy"]])
    );
}

#[test]
fn batch_is_all_or_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a UNIQUE, b REFERENCES t(a) DEFERRABLE INITIALLY DEFERRED)");
    let good = batch(&[
        "INSERT INTO t(a) VALUES (1)",
        "INSERT INTO t(a) VALUES (2), (3)",
    ]);
    let Ok(Answer::Done { changes, last_id }) = b.act(&good) else {
        panic!()
    };
    assert_eq!((changes, last_id), (3, Some(3)));
    for (list, class, at) in [
        (
            ["DELETE FROM t", "INSERT INTO t(a) VALUES (1), (1)"],
            SqlFailClass::Constraint,
            Some(1),
        ),
        (
            [
                "DELETE FROM t",
                "INSERT OR ROLLBACK INTO t(a) VALUES (1), (1)",
            ],
            SqlFailClass::Constraint,
            Some(1),
        ),
        (["DELETE FROM t", "SELECT 1"], SqlFailClass::Denied, Some(1)),
        (["DELETE FROM t", "COMMIT"], SqlFailClass::Denied, Some(1)),
        (
            ["DELETE FROM t", "DELETE FROM u"],
            SqlFailClass::Syntax,
            Some(1),
        ),
        (
            ["DELETE FROM u", "DELETE FROM t"],
            SqlFailClass::Syntax,
            Some(0),
        ),
        // Found at the end of the transaction, so of no statement.
        (
            ["DELETE FROM t", "INSERT INTO t VALUES (1, 99)"],
            SqlFailClass::Constraint,
            None,
        ),
    ] {
        assert_eq!(failed(b.act(&batch(&list))), (class, at), "{list:?}");
        assert!(b.conn().is_autocommit());
        assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[3]]));
    }
}

#[test]
fn migrate_steps() {
    let dir = tempfile::tempdir().unwrap();
    let make = ["CREATE TABLE t(a)"];
    let wrong = (SqlFailClass::WrongSchema, None);
    let mut b = Bench::new(dir.path());
    for (from, to) in [(1, 2), (0, 0), (0, 4)] {
        assert_eq!(failed(b.act(&migrate(from, to, &make))), wrong);
    }
    // Half of a step is none.
    let half = migrate(0, 1, &["CREATE TABLE t(a)", "CREATE TABLE t(a)"]);
    assert_eq!(failed(b.act(&half)), (SqlFailClass::Syntax, Some(1)));
    assert!(b.act(&migrate(0, 1, &make)).is_ok());
    assert_eq!(failed(b.act(&migrate(0, 1, &make))), wrong);
    assert!(b.act(&migrate(1, 3, &["ALTER TABLE t ADD b"])).is_ok());
    drop(b);
    let mut b = Bench::with(dir.path(), ID, MIB, 5);
    assert_eq!(b.said.unwrap().schema, 3);
    // Too late after the first statement.
    assert_eq!(b.ok("SELECT a, b FROM t"), json!([]));
    assert_eq!(failed(b.act(&migrate(3, 4, &["DROP TABLE t"]))), wrong);
}

#[test]
fn newer_schema_refuses_everything() {
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    drop(b);
    raw(&file(dir.path()))
        .execute_batch("PRAGMA user_version = 4")
        .unwrap();
    let before = std::fs::read(file(dir.path())).unwrap();
    let mut b = Bench::new(dir.path());
    assert_eq!(
        (b.state(), b.said.unwrap().schema),
        (DatabaseState::Newer, 4)
    );
    for a in [
        one("SELECT 1", json!([])),
        batch(&["DELETE FROM t", "DELETE FROM t"]),
        migrate(4, 5, &["DROP TABLE t"]),
    ] {
        assert_eq!(failed(b.act(&a)), (SqlFailClass::NewerSchema, None));
    }
    drop(b);
    assert_eq!(std::fs::read(file(dir.path())).unwrap(), before);
    assert_eq!(
        Bench::with(dir.path(), ID, MIB, 4).state(),
        DatabaseState::Ok
    );
}

#[test]
fn damaged_file_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let mut other = Bench::with(dir.path(), OTHER, MIB, 3);
    other.ok("CREATE TABLE t(a)");
    let mut b = Bench::with(dir.path(), ID, 8 * MIB, 3);
    b.ok("CREATE TABLE t(a)");
    b.ok("INSERT INTO t VALUES (randomblob(400000)), (randomblob(400000))");
    drop(b);
    let good = std::fs::read(file(dir.path())).unwrap();
    let half = good[..good.len() / 2].to_vec();
    let id = PluginId::parse(ID).unwrap();
    for bytes in [
        b"no database at all, but long enough".to_vec(),
        vec![7; 9000],
        half,
    ] {
        std::fs::write(file(dir.path()), &bytes).unwrap();
        let mut b = Bench::with(dir.path(), ID, 8 * MIB, 3);
        assert_eq!(b.state(), DatabaseState::Damaged);
        for _ in 0..2 {
            assert_eq!(b.class("SELECT 1"), SqlFailClass::Damaged);
            assert_eq!(b.class("CREATE TABLE u(a)"), SqlFailClass::Damaged);
        }
        // Kept for a rescue, over an older one, and nothing new is made.
        assert_eq!(
            std::fs::read(folder(dir.path(), ID).join("damaged.db")).unwrap(),
            bytes
        );
        assert!(!file(dir.path()).exists());
        drop(b);
        assert_eq!(Bench::new(dir.path()).state(), DatabaseState::Damaged);
        assert!(!file(dir.path()).exists());
        // The user's own decision.
        saved::start_empty(dir.path(), &id).unwrap();
        let mut b = Bench::new(dir.path());
        assert_eq!(b.state(), DatabaseState::New);
        b.ok("CREATE TABLE u(a)");
        drop(b);
        other.ok("INSERT INTO t VALUES (1)");
    }
    // Damage that opening does not see comes out in the statement that meets it.
    let mut bytes = good;
    let n = bytes.len();
    bytes[4096..n].fill(0xa5);
    std::fs::write(file(dir.path()), &bytes).unwrap();
    let mut b = Bench::with(dir.path(), ID, 8 * MIB, 3);
    assert_eq!(
        b.class("SELECT sum(length(a)) FROM t"),
        SqlFailClass::Damaged
    );
    assert_eq!(b.db.state, State::Damaged);
    assert!(!file(dir.path()).exists());
}

/// Another program that shares the file with nobody (a backup): the plugin waits, and a good
/// database is not taken for a damaged one.
#[cfg(windows)]
#[test]
fn a_file_in_use_is_opened_later() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    b.ok("INSERT INTO t VALUES (7)");
    drop(b);
    let mut how = std::fs::OpenOptions::new();
    let held = how.read(true).share_mode(0).open(file(dir.path())).unwrap();
    let mut b = Bench::new(dir.path());
    assert_eq!(b.said, None);
    assert_eq!(b.class("SELECT a FROM t"), SqlFailClass::Io);
    drop(held);
    assert_eq!(b.ok("SELECT a FROM t"), json!([[7]]));
    assert!(!folder(dir.path(), ID).join("damaged.db").exists());
}

/// A file this user may not read: every action says so, and it is not set aside.
#[cfg(unix)]
#[test]
fn a_file_without_rights_stays_in_its_place() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mut b = Bench::new(dir.path());
    b.ok("CREATE TABLE t(a)");
    b.ok("INSERT INTO t VALUES (7)");
    drop(b);
    let path = file(dir.path());
    let mode = |m| std::fs::set_permissions(&path, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0);
    if std::fs::File::open(&path).is_ok() {
        return; // root reads everything
    }
    let mut b = Bench::new(dir.path());
    assert_eq!(b.said, None);
    assert_eq!(b.class("SELECT a FROM t"), SqlFailClass::Io);
    assert!(!folder(dir.path(), ID).join("damaged.db").exists());
    mode(0o600);
    assert_eq!(b.ok("SELECT a FROM t"), json!([[7]]));
}

/// Spaces, letters of other alphabets, and more than the 260 characters Windows takes in a plain
/// path.
#[test]
fn a_long_path_with_any_letters_opens() {
    let dir = tempfile::tempdir().unwrap();
    let mut data = dir.path().join("Zoë Müller 宇宙");
    while data.as_os_str().len() < 300 {
        data.push("a folder with a long name");
    }
    std::fs::create_dir_all(&data).unwrap();
    let mut b = Bench::new(&data);
    assert_eq!(b.state(), DatabaseState::New);
    b.ok("CREATE TABLE t(a)");
    b.ok("INSERT INTO t VALUES (7)");
    #[cfg(windows)]
    assert!(b.conn().path().unwrap().starts_with(r"\\?\"));
    drop(b);
    assert!(file(&data).is_file());
    let mut b = Bench::new(&data);
    assert_eq!(b.ok("SELECT a FROM t"), json!([[7]]));
}

/// The first page of the first write never reached the disk; the journal did.
#[test]
fn a_crash_in_the_first_write_is_no_damage() {
    let dir = tempfile::tempdir().unwrap();
    let away = tempfile::tempdir().unwrap();
    let other = away.path().join("x.db");
    let c = raw(&other);
    // The journal is on the disk once pages of an open transaction are.
    c.execute_batch("PRAGMA cache_size = 1; BEGIN; CREATE TABLE t(a); INSERT INTO t VALUES (randomblob(400000))")
        .unwrap();
    let journal = std::fs::read(away.path().join("x.db-journal")).unwrap();
    let len = std::fs::metadata(&other).unwrap().len();
    assert!(len > 4096 && journal.len() >= 512);
    drop(c);
    drop(Bench::new(dir.path()));
    let place = folder(dir.path(), ID).join("data.db-journal");
    std::fs::write(file(dir.path()), vec![0; len as usize]).unwrap();
    std::fs::write(&place, &journal).unwrap();
    let mut b = Bench::new(dir.path());
    assert_eq!((b.state(), b.said.unwrap().used), (DatabaseState::New, 0));
    b.ok("CREATE TABLE u(a)");
    assert!(!folder(dir.path(), ID).join("damaged.db").exists());
    drop(b);
    // One that helps nothing leaves it damaged.
    std::fs::write(file(dir.path()), vec![7; 9000]).unwrap();
    std::fs::write(&place, vec![7; 600]).unwrap();
    assert_eq!(Bench::new(dir.path()).state(), DatabaseState::Damaged);
    assert!(folder(dir.path(), ID).join("damaged.db").exists());
}

// --- With a runner -------------------------------------------------------------------------------

fn rig(services: &Services, id: &'static str) -> Rig {
    Rig::new(services, &slot(id, 1000), &["data:1048576"])
}

/// Runs until the plugin was told `n` things. The worker has a clock of its own.
fn told(rig: &mut Rig, n: usize) -> Vec<EventKind> {
    let end = Instant::now() + Duration::from_secs(60);
    let mut all = Vec::new();
    while all.len() < n {
        assert!(Instant::now() < end, "{all:?}");
        all.extend(rig.seen());
        std::thread::sleep(Duration::from_millis(2));
    }
    all
}

fn services(data: &Path) -> Services {
    Services::new(Some(data.into()), BackendLink::default())
}

/// The machine that runs the tests may have less than the floor free.
fn has_space(data: &Path) -> bool {
    FreeSpace::new(data.into()).bytes() >= FREE_SPACE_FLOOR
}

#[test]
fn stop_closes_and_rolls_back() {
    let dir = tempfile::tempdir().unwrap();
    if !has_space(dir.path()) {
        return;
    }
    let s = services(dir.path());
    let mut r = rig(&s, ID);
    let new = r.data().unwrap();
    assert_eq!(
        (new.state, new.used, new.limit),
        (DatabaseState::New, 0, MIB)
    );
    // Runs for 5 s if nobody stops it.
    let endless = format!("CREATE TABLE u AS {ENDLESS}");
    let mut all = r.act(vec![migrate(0, 1, &["CREATE TABLE t(a)", &endless])]);
    let journal = folder(dir.path(), ID).join("data.db-journal");
    let end = Instant::now() + Duration::from_secs(20);
    while !journal.exists() {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(2));
    }
    all.extend(r.seen());
    assert!(all.is_empty(), "{all:?}");
    let began = Instant::now();
    r.stop();
    assert!(
        began.elapsed() < Duration::from_secs(3),
        "{:?}",
        began.elapsed()
    );
    // Nothing holds it, and nothing of the step is there.
    std::fs::rename(file(dir.path()), dir.path().join("moved")).unwrap();
    std::fs::rename(dir.path().join("moved"), file(dir.path())).unwrap();
    let mut b = Bench::new(dir.path());
    assert_eq!(b.said.unwrap().schema, 0);
    assert_eq!(b.ok("SELECT count(*) FROM sqlite_schema"), json!([[0]]));
}

#[test]
fn answers_come_as_events_and_a_full_queue_is_busy() {
    let dir = tempfile::tempdir().unwrap();
    let s = services(dir.path());
    let mut r = rig(&s, ID);
    let mut all = r.act(vec![
        one("SELECT 1 AS a, 'x' AS b", json!([])),
        one("SELEC", json!([])),
    ]);
    all.extend(told(&mut r, 2 - all.len()));
    assert_eq!(
        all,
        [
            EventKind::SqlRows {
                id: 1,
                columns: vec![Opaque("a".into()), Opaque("b".into())],
                count: 1,
                truncated: false,
                body: Opaque("[[1,\"x\"]]".into()),
            },
            EventKind::SqlFailed {
                id: 1,
                class: SqlFailClass::Denied,
                at: None
            }
        ]
    );
    // 250 ms each at first: the queue fills faster.
    let mut n = 0;
    let mut all = Vec::new();
    for _ in 0..4 {
        let some = vec![one(ENDLESS, json!([])); 15];
        n += some.len();
        all.extend(r.act(some));
    }
    all.extend(told(&mut r, n - all.len()));
    let of = |c| {
        let is = |e: &&EventKind| matches!(e, EventKind::SqlFailed { class, .. } if *class == c);
        all.iter().filter(is).count()
    };
    assert_eq!(all.len(), n);
    assert!(of(SqlFailClass::Busy) > 0);
    assert!(of(SqlFailClass::Timeout) > 0 && of(SqlFailClass::RateLimited) > 0);
    r.stop();
    assert!(lock(&r.audit).iter().any(|l| l.starts_with("data: ")));
}

/// Hands its sink to the test.
struct Catch(Arc<Mutex<Option<EventSink>>>);

impl Service for Catch {
    fn name(&self) -> &'static str {
        "catch"
    }
    fn grants(&self) -> &'static [&'static str] {
        &["data"]
    }
    fn on_start(&mut self, cx: &mut Cx<'_>) {
        *lock(&self.0) = Some(cx.events.clone());
    }
    fn on_action(&mut self, _: &Action, _: &mut Cx<'_>) -> Outcome {
        Outcome::NotMine
    }
    fn on_stop(&mut self, _: StopCause) {}
}

/// A write that cannot be told is not done.
#[test]
fn no_write_without_room_for_its_answer() {
    let rows = |len: usize| EventKind::SqlRows {
        id: 9,
        columns: vec![Opaque("a".into())],
        count: 1,
        truncated: false,
        body: Opaque("x".repeat(len)),
    };
    let insert = "INSERT INTO t VALUES (hex(zeroblob(100000)))";
    let returning = format!("{insert} RETURNING a");
    let some = 200_000;
    let big = MAX_QUEUED_BYTES / some;
    // The size and number of what waits, the statement, the rows then, and what is told.
    for (len, n, sql, stored, told) in [
        (1, QUEUE, insert, 0, None),
        (1, QUEUE - 1, insert, 1, Some(true)),
        (some, big, &returning, 0, Some(false)),
        (some, big - 2, &returning, 1, Some(true)),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let s = services(dir.path());
        let sink = Arc::new(Mutex::new(None));
        let catch = Catch(sink.clone());
        let mut r = Rig::with(&s, &slot(OTHER, 1000), &["data:1048576"], |mut all| {
            all.push(Box::new(catch));
            all
        });
        let sink = lock(&sink).take().unwrap();
        for _ in 0..n {
            assert_eq!(sink.push(rows(len)), Pushed::Queued);
        }
        let mut b = Bench::new(dir.path());
        b.ok("CREATE TABLE t(a)");
        let (jobs, queue) = sync_channel(1);
        jobs.send(one(sql, json!([]))).unwrap();
        drop(jobs);
        b.db.serve(&queue, &sink, &|| {});
        drop(b);
        let mut b = Bench::new(dir.path());
        assert_eq!(b.ok("SELECT count(*) FROM t"), json!([[stored]]));
        let got: Vec<_> = (r.seen().into_iter())
            .filter_map(|e| match e {
                EventKind::SqlRows { id: 1, .. } | EventKind::SqlDone { id: 1, .. } => Some(true),
                EventKind::SqlFailed { id: 1, class, .. } => {
                    assert_eq!(class, SqlFailClass::Busy);
                    Some(false)
                }
                _ => None,
            })
            .collect();
        assert_eq!(got, Vec::from_iter(told), "{n} of {len}");
        r.stop();
    }
}

/// The actions that wait are bounded by size too.
#[test]
fn large_actions_do_not_pile_up() {
    let dir = tempfile::tempdir().unwrap();
    let s = services(dir.path());
    let mut r = rig(&s, ID);
    let mut all = r.act(vec![one(ENDLESS, json!([]))]);
    let big = one("SELECT length(?1)", json!(["x".repeat(200_000)]));
    let mut n = 1;
    for _ in 0..3 {
        all.extend(r.act(vec![big.clone(); 5]));
        n += 5;
    }
    all.extend(told(&mut r, n - all.len()));
    let busy = |e: &&EventKind| matches!(e, EventKind::SqlFailed { class, .. } if *class == SqlFailClass::Busy);
    assert!(all.iter().filter(busy).count() >= 5, "{all:?}");
    // And there is room again.
    let mut all = r.act(vec![big]);
    all.extend(told(&mut r, 1 - all.len()));
    assert!(matches!(all[..], [EventKind::SqlRows { .. }]));
    r.stop();
}

#[test]
fn no_sql_text_in_host_output() {
    const MARKER: &str = "made_up_marker";
    let dir = tempfile::tempdir().unwrap();
    let s = services(dir.path());
    let mut r = rig(&s, ID);
    let actions = vec![
        one(&format!("SELECT '{MARKER}' AS {MARKER}"), json!([])),
        one(&format!("SELECT {MARKER} FROM {MARKER}"), json!([])),
        one("SELECT ?1, abs(?1), json(?1)", json!([MARKER])),
        batch(&[&format!("INSERT INTO {MARKER} VALUES (1)"), "DELETE FROM x"]),
        migrate(0, 1, &[&format!("CREATE TABLE {MARKER}({MARKER})")]),
    ];
    let mut out = format!("{actions:?}");
    let mut all = r.act(actions);
    all.extend(told(&mut r, 5 - all.len()));
    out += &format!("{all:?}");
    for kind in all {
        let e = Event {
            now_ms: 1,
            mono_ms: 1,
            kind,
        };
        out += &format!("{e:?}");
    }
    r.stop();
    out += &lock(&r.audit).join("\n");
    assert!(out.contains("data: "));
    assert!(!out.contains(MARKER), "{out}");
}

/// The row reads different when a file turns out to be damaged; the other plugin goes on.
#[test]
fn damage_is_told_and_stays_with_its_plugin() {
    let dir = tempfile::tempdir().unwrap();
    let s = services(dir.path());
    let id = PluginId::parse(ID).unwrap();
    let path = saved::database_path(dir.path(), &id).unwrap();
    let c = raw(&path);
    c.execute_batch("CREATE TABLE t(a); INSERT INTO t VALUES (randomblob(400000))")
        .unwrap();
    drop(c);
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[4096..].fill(0xa5);
    std::fs::write(&path, bytes).unwrap();
    let (mut r, mut other) = (rig(&s, ID), rig(&s, OTHER));
    assert_eq!(r.data().unwrap().state, DatabaseState::Ok);
    let mut all = r.act(vec![one("SELECT sum(length(a)) FROM t", json!([]))]);
    all.extend(told(&mut r, 1 - all.len()));
    let damaged = SqlFailClass::Damaged;
    assert!(matches!(all[..], [EventKind::SqlFailed { class, .. }] if class == damaged));
    let mut all = other.act(vec![one("SELECT 1", json!([]))]);
    all.extend(told(&mut other, 1 - all.len()));
    assert!(matches!(all[..], [EventKind::SqlRows { .. }]));
    r.stop();
    other.stop();
    assert_eq!(r.changed.load(Ordering::SeqCst), 1);
    assert_eq!(saved::data_state(dir.path(), &id, 3), DataState::Damaged);
}

#[test]
fn without_the_grant_no_file_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let s = services(dir.path());
    let mut r = Rig::new(&s, &slot(ID, 1000), &["storage:1024"]);
    assert_eq!(r.data(), None);
    assert!(r.act(vec![one("SELECT 1", json!([]))]).is_empty());
    assert!(lock(&r.audit).iter().any(|l| l.contains("sql")));
    r.stop();
    assert!(!dir.path().join("plugins/data").exists());
    // And a service without a start opens nothing either.
    let start = Start {
        audit: Arc::new(|_, _| {}),
        changed: Arc::new(|| {}),
        data: None,
        values: Vec::new(),
        slug: None,
        sign_in: None,
        server: None,
    };
    drop(s.for_slot(&slot(ID, 1000), start));
    assert!(!dir.path().join("plugins/data").exists());
}
