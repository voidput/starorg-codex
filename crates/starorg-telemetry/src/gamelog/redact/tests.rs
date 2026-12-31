//! Made-up values only. Addresses are from the documentation ranges.

use super::*;
use crate::gamelog::{GameLog, LineTap, LogEvent, RawLine};

const TS: &str = "<2026-01-02T03:04:05.000Z> ";

fn known() -> Known {
    Known::new(["testuser", "TEST-PC"])
}

/// With nothing learned from the log.
fn redact(line: &str, known: &Known) -> Option<CleanLine> {
    super::redact(line, known, &Learned::default())
}

/// What the log says up to and in the last of `bodies`, and each of them cleaned with what was
/// known at that line.
fn log_of(bodies: &[&str]) -> (Arc<Learned>, Vec<String>) {
    let mut learned = Arc::default();
    let out = bodies
        .iter()
        .map(|body| {
            let line = format!("{TS}{body}");
            Learned::learn(&mut learned, &line);
            let out = super::redact(&line, &known(), &learned).expect("sent");
            out.as_str().strip_prefix(TS).unwrap().to_string()
        })
        .collect();
    (learned, out)
}

fn red(body: &str) -> String {
    let line = format!("{TS}{body}");
    let out = redact(&line, &known()).unwrap_or_else(|| panic!("held back: {body}"));
    out.as_str()
        .strip_prefix(TS)
        .expect("the stamp stays")
        .to_string()
}

/// Every form a value of a key has in a line, `%K` for the key and `%V` for the value.
const FORMS: [&str; 16] = [
    "x %K=%V y",
    "x %K= %V y",
    "x %K: %V y",
    "x %K:%V y",
    "x %K : %V y",
    "x %K[%V] y",
    "x %K [%V] y",
    "x %K(%V) y",
    "x %K={%V} y",
    "x %K \"%V\" y",
    "x %K=\"%V\" y",
    "x %K='%V' y",
    "x {\"%K\":\"%V\",\"y\":1}",
    "x {\"%K\": %V, \"y\": 1}",
    "x {\\\"%K\\\":\\\"%V\\\"} y",
    "x - %K %V - y",
];

/// One fixture for each row of the table and each form of a key's value.
#[test]
fn redact_table() {
    let rows: [(&[&str], &str); 3] = [
        (
            &[
                "token",
                "authTicket",
                "Authority",
                "session",
                "@session",
                "@env_session",
                "sessionId",
                "PASSWORD",
                "passwd",
                "client_secret",
                "cookie",
                "jwt",
                "ssoKey",
                "Credentials",
                "Bearer",
                "Session ID",
                "session-id",
                "auth code",
                "Access-Token Value",
            ],
            "[removed:sign-in]",
        ),
        (
            &[
                "port",
                "ip",
                "addr",
                "address",
                "host",
                "hostname",
                "endpoint",
                "server",
                "remoteAddr",
                "serverPort",
                "SERVER_IP",
                "remotePort",
                "clientIP",
                "server-id",
                "Server No",
            ],
            "[removed:address]",
        ),
        (
            &[
                "accountId",
                "account",
                "acct",
                "userid",
                "UserId",
                "user_id",
                "citizenId",
                "customer",
            ],
            "[removed:account]",
        ),
    ];
    for (keys, mark) in rows {
        for key in keys {
            for form in FORMS {
                // A name, a number and a word with marks: none has a shape of its own.
                for value in ["Zq7", "4711", "a.b+c/d"] {
                    let line = form.replace("%K", key).replace("%V", value);
                    let want = form.replace("%K", key).replace("%V", mark);
                    assert_eq!(red(&line), want, "{line}");
                }
            }
            // The bare form ends at a space, " - ", a comma and the end of the line.
            for (line, want) in [
                (format!("{key} Zq7"), format!("{key} {mark}")),
                (format!("{key} Zq7, y"), format!("{key} {mark}, y")),
                (format!("{key}   Zq7 y"), format!("{key}   {mark} y")),
                (format!("{key} - y"), format!("{key} - y")),
                (format!("<{key}> y"), format!("<{key}> y")),
            ] {
                assert_eq!(red(&line), want);
            }
        }
    }
    // By their shape alone.
    for (secret, mark) in [
        (
            "eyJhbGciOiJub25l.eyJzdWIiOiJ0ZXN0In0.c2ln",
            "[removed:sign-in]",
        ),
        ("pilot.one@mail.example.org", "[removed:sign-in]"),
        ("0123456789abcdef0123456789abcdef", "[removed:code]"),
        ("QWxhZGRpbjpvcGVuIHNlc2FtZSBtYWRlIHVw", "[removed:code]"),
        ("Zm9v-YmFy1x2_b3JfbWFkZS11cC0x-Mi0z", "[removed:code]"),
        ("11111111-2222-3333-4444-555555555555", "[removed:code]"),
        ("192.0.2.9", "[removed:address]"),
        ("192.0.2.9:64090", "[removed:address]"),
        ("010.000.000.001", "[removed:address]"),
        ("2001:db8::1", "[removed:address]"),
        ("[2001:db8::1]:64090", "[removed:address]"),
        ("fe80::1%eth0", "[removed:address]"),
        ("::ffff:192.0.2.9", "[removed:address]"),
        ("00:00:5e:00:53:01", "[removed:address]"),
        ("00-00-5E-00-53-01", "[removed:address]"),
        (
            "https://api.example.org/a/b?c=d&e=[f]#g",
            "[removed:address]",
        ),
        ("game.example.org:8000", "[removed:address]"),
        ("testuser", "[removed:user]"),
        ("TESTUSER", "[removed:user]"),
        ("test-pc", "[removed:user]"),
    ] {
        for (a, b) in [
            ("x ", " y"),
            ("x <", "> y"),
            ("x \"", "\" y"),
            ("x (", ")"),
            ("", ""),
        ] {
            assert_eq!(
                red(&format!("{a}{secret}{b}")),
                format!("{a}{mark}{b}"),
                "{secret}"
            );
        }
        // A URL ends at a space, a quote or an angle bracket only.
        if !secret.contains("://") {
            assert_eq!(red(&format!("x|{secret}|y")), format!("x|{mark}|y"));
            assert_eq!(red(&format!("x {secret}, y")), format!("x {mark}, y"));
        }
    }
    for (line, want) in [
        (
            "Authorization: Bearer Zq7 y",
            "Authorization: [removed:sign-in] y",
        ),
        ("sent Bearer Zq7 y", "sent Bearer [removed:sign-in] y"),
        ("in [192.0.2.9] y", "in [[removed:address]] y"),
        ("a C:\\Users\\Zq7\\f.txt", "a [removed:path]"),
        ("a Z:/home/Zq7/f g.txt\" y", "a [removed:path]\" y"),
        ("a 'C:\\Zq7\\f' y", "a '[removed:path]' y"),
        ("a[C:\\Zq7 b\\f] y", "a[[removed:path]] y"),
        ("a \\\\TEST-NAS\\Zq7 b\\f", "a [removed:path]"),
        ("a=/home/Zq7", "a=[removed:path]"),
        ("a (/opt/Zq7/b c) y", "a ([removed:path]) y"),
        ("a /one y", "a /one y"),
        ("a 1/2/3 y", "a 1/2/3 y"),
    ] {
        assert_eq!(red(line), want);
    }
}

/// A line of every shape a parser reads: `gamelog/` (session, people, stints, missions,
/// signals) and `starorg_core::blueprints::logscan`. For each, what must be gone and what must
/// stay. The shapes are those of the parsers' own tests.
struct Shape {
    /// The words the parser looks for: they are in its source.
    marks: &'static [&'static str],
    line: &'static str,
    gone: &'static [&'static str],
    stays: &'static [&'static str],
}

/// The current character's login: names the account id and the handle.
const LOGIN: &str = "[Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 200000001001 - accountId 7654321 - name TestUser - state STATE_CURRENT [Team_GameServices][Login]";
const FRIENDS: &str = "[Notice] <SubscribeToFriendMessages> Subscribing player 7654321 to contacts topics [Team_GameServices][Social]";

/// The friends service names the id only by where it stands, so this holds before the login too.
#[test]
fn the_account_id_goes_where_no_key_names_it() {
    assert_eq!(
        red(FRIENDS),
        "[Notice] <SubscribeToFriendMessages> Subscribing player [removed:account] to contacts topics [Team_GameServices][Social]"
    );
    for (line, want) in [
        (
            "Unsubscribed user: 7654321, x",
            "Unsubscribed user: [removed:account], x",
        ),
        (
            "subscribing Player[7654321] x",
            "subscribing Player[[removed:account]] x",
        ),
        ("subscribe friend 42", "subscribe friend [removed:account]"),
        // A name there, and in-game ids everywhere else, stay.
        (
            "Subscribing player TestPilot_1 x",
            "Subscribing player TestPilot_1 x",
        ),
        ("Subscribing player 7Test x", "Subscribing player 7Test x"),
        (
            "<SubscribeToPlayerSocial> Subscribed to player 200000001002 x",
            "<SubscribeToPlayerSocial> Subscribed to player 200000001002 x",
        ),
        (
            "instance info for player 200000001002",
            "instance info for player 200000001002",
        ),
    ] {
        assert_eq!(red(line), want);
    }
}

#[test]
fn a_learned_account_id_goes_from_every_later_line() {
    let (_, out) = log_of(&[
        "an early line with 7654321 in it",
        LOGIN,
        FRIENDS,
        "topic/7654321/inbox, x_7654321, \"7654321\" [7654321] k=7654321.",
        "number 76543210, 17654321 and 200007654321 are others",
        "geid 200000001001 at 765432 for 7654322",
    ]);
    // Nothing tells what the number is before a line names it.
    assert_eq!(out[0], "an early line with 7654321 in it");
    for line in &out[1..4] {
        assert!(!line.contains("7654321"), "{line}");
    }
    assert_eq!(
        out[3],
        "topic/[removed:account]/inbox, x_[removed:account], \"[removed:account]\" [[removed:account]] k=[removed:account]."
    );
    assert_eq!(
        out[4],
        "number 76543210, 17654321 and 200007654321 are others"
    );
    assert_eq!(out[5], "geid 200000001001 at 765432 for 7654322");
}

#[test]
fn what_an_account_id_is_learned_from() {
    for line in [
        "accountId 7654321",
        "x AccountID=7654321; y",
        "x account_id: \"7654321\" y",
        "{\"accountId\":7654321,\"n\":1}",
        "Account Number [7654321]",
        "account 7654321",
        "User ID: 7654321",
        "citizenId=7654321",
        "session{\"user\":{\"accountId\":\"7654321\"}}",
    ] {
        let (learned, out) = log_of(&[line, "then 7654321 x"]);
        assert_eq!(learned.accounts.len(), 1, "{line}");
        assert_eq!(out[1], "then [removed:account] x", "{line}");
    }
    for line in [
        // Too short to be told from another number, or no number.
        "accountId 123",
        "accountId 0000",
        "accountId Zq7654321",
        "accountId 7654321x",
        "accountId 123456789012345678901",
        // Something of an account, and no account at all.
        "accountBalance 7654321",
        "Citizen-12 [7654321]",
        "geid 7654321",
        "PlayerId[7654321]",
        "Subscribing player 7654321",
    ] {
        let (learned, out) = log_of(&[line, "then 7654321 x"]);
        assert_eq!(learned.accounts.len(), 0, "{line}");
        assert_eq!(out[1], "then 7654321 x", "{line}");
    }
    // Bounded: the oldest goes.
    let mut learned = Arc::default();
    for n in 0..LEARNED_MAX + 3 {
        Learned::learn(&mut learned, &format!("{TS}accountId {}", 5000 + n));
    }
    assert_eq!(learned.accounts.len(), LEARNED_MAX);
    assert!(!learned.is_account(b"5000") && learned.is_account(b"5018"));
}

/// The OS user of these tests is `testuser`, the player `TestUser`.
#[test]
fn your_handle_stays_where_the_pc_has_the_same_name() {
    for login in [
        LOGIN,
        "[Notice] <Legacy login response> [CIG-net] User Login Success - Handle[TestUser] - Time[1] [Login]",
        "[Notice] <CLoginSession> [CompleteAuthentication] {success} Fully authenticated : handle[TestUser] hub[1] in 3.25s [Login]",
        "<Destinations> 3 destinations received for player [TestUser]",
    ] {
        let kept = [
            "Player[TestUser] Attachment[x]",
            "Request[1] Type[Store] for 'TestUser' [200000001001]",
            "nickname=\"TestUser\" playerGEID=1",
            "{\\\"nickname\\\":\\\"TestUser\\\"}",
            "token for User[TestUser, 1] on x",
            "TestUser",
            "ends with TestUser. And TestUser's ship, (TestUser)",
            "from TestUser to x - TestUser - y",
        ];
        // Before the login nothing says that it is the handle.
        assert!(!red(kept[0]).contains("TestUser"));
        let (_, out) = log_of(&[&[login][..], &kept].concat());
        assert!(out[0].contains("TestUser"), "{}", out[0]);
        for (line, out) in kept.iter().zip(&out[1..]) {
            // The value of `token` in one of them goes as before.
            let want = red(&line.replace("TestUser", "TestPilot")).replace("TestPilot", "TestUser");
            assert_eq!(*out, want);
        }
    }
}

#[test]
fn the_name_of_the_pc_goes_beside_the_handle() {
    let pc = "[removed:user]";
    let path = "[removed:path]";
    let rows = [
        // In a path, whole or a piece of one.
        ("at C:\\Users\\TestUser\\a b.txt", format!("at {path}")),
        ("at Z:/home/TestUser", format!("at {path}")),
        ("Users\\TestUser", format!("Users\\{pc}")),
        ("TestUser/Documents", format!("{pc}/Documents")),
        // In other letters than the handle, and this PC's other name.
        (
            "for user 'testuser' on TEST-PC",
            format!("for user '{pc}' on {pc}"),
        ),
        ("TESTUSER was here", format!("{pc} was here")),
        // A longer name, a name in a network.
        (
            "TestUser-Desktop and my-TestUser",
            format!("{pc}-Desktop and my-{pc}"),
        ),
        (
            "TestUser@box, TestUser.local.",
            format!("{pc}@box, {pc}.local."),
        ),
        // After a key that says so.
        ("USERNAME=TestUser", format!("USERNAME={pc}")),
        ("USER=TestUser", format!("USER={pc}")),
        ("User Name: TestUser", format!("User Name: {pc}")),
        (
            "Username 'TestUser' signed in",
            format!("Username '{pc}' signed in"),
        ),
        (
            "COMPUTERNAME = \"TestUser\"",
            format!("COMPUTERNAME = \"{pc}\""),
        ),
        ("on machine [TestUser]", format!("on machine [{pc}]")),
        ("Computer: TestUser", format!("Computer: {pc}")),
    ];
    let bodies: Vec<&str> = [LOGIN]
        .into_iter()
        .chain(rows.iter().map(|r| r.0))
        .collect();
    let (_, out) = log_of(&bodies);
    for ((_, want), out) in rows.iter().zip(&out[1..]) {
        assert_eq!(out, want);
    }
}

/// The words of a login inside another line do not make a handle.
#[test]
fn a_quoted_login_does_not_free_the_name() {
    for line in [
        "[Notice] <Made Up> \"<Legacy login response> User Login Success - Handle[TestUser]\"",
        "[Notice] <Made Up> 'Fully authenticated : handle[TestUser]'",
        "Player[TestUser] nickname=\"TestUser\"",
    ] {
        assert_eq!(log_of(&[line]).0.handles.len(), 0, "{line}");
    }
}

const M: &str = "00000000-0000-0000-0000-0000000000a1";

const SHAPES: &[Shape] = &[
    // session.rs
    Shape {
        marks: &["Log started on "],
        line: "Log started on Fri Jan  2 03:04:05 2026",
        gone: &[],
        stays: &["Fri Jan  2 03:04:05 2026"],
    },
    Shape {
        marks: &["FileVersion:"],
        line: "FileVersion: 5.0.178.9999",
        gone: &[],
        stays: &["5.0.178.9999"],
    },
    Shape {
        marks: &["Executable:"],
        line: "Executable: Z:\\home\\zq7\\My Games\\StarCitizen\\PTU\\Bin64\\StarCitizen.exe",
        gone: &["zq7", "My Games", "Bin64"],
        stays: &["Executable:"],
    },
    Shape {
        marks: &["<Join PU> "],
        line: "[Notice] <Join PU> address[192.0.2.7] port[64123] shard[pub_use1b_99999_010] locationId[1] @env_session[zq7] @session[zq8] [Team_X]",
        gone: &["192.0.2.7", "64123", "zq7", "zq8"],
        stays: &["pub_use1b_99999_010"],
    },
    Shape {
        marks: &["<Update Shard Id> New Shard Id: "],
        line: "[Notice] <Update Shard Id> New Shard Id: pub_euw1b_99999_020. [Team_X]",
        gone: &[],
        stays: &["pub_euw1b_99999_020"],
    },
    Shape {
        marks: &["Loading screen for "],
        line: "Loading screen for Test_System : SC_Default closed after 12.5 seconds",
        gone: &[],
        stays: &["Test_System", "SC_Default", "12.5"],
    },
    Shape {
        marks: &["<AccountLoginQueueStatus> "],
        line: "[Notice] <AccountLoginQueueStatus> Login queue: queue name test_queue - position 12 - eta (seconds) 90 [Login]",
        gone: &[],
        stays: &["test_queue", "position 12", "90"],
    },
    Shape {
        marks: &["[LegacyLoginQueue] {"],
        line: "[LegacyLoginQueue] {QUEUED} LoginQueue[4]",
        gone: &[],
        stays: &["{QUEUED}", "[4]"],
    },
    Shape {
        marks: &[
            "<CLoginSession> [CompleteAuthentication] {success} Fully authenticated",
            "Fully authenticated : handle[",
        ],
        line: "[Notice] <CLoginSession> [CompleteAuthentication] {success} Fully authenticated : handle[TestPilot_Self] hub[1] in 3.25s [Login]",
        gone: &[],
        stays: &["handle[TestPilot_Self]", "in 3.25s"],
    },
    Shape {
        marks: &["<Hub> ", "<CHubClient> "],
        line: "[Notice] <CHubClient> disconnected - status[14] - game.example.org:443 [Hub]",
        gone: &["game.example.org", "443"],
        stays: &["status[14]"],
    },
    Shape {
        marks: &["<Channel Disconnected> cause=", "node_id="],
        line: "[Notice] <Channel Disconnected> cause=1 reason=\"Player requested disconnect\" frame=9 map=\"megamap\" gamerules=\"SC_Default\" hostType=\"Zq7\" remoteAddr=192.0.2.7:64000 localAddr=198.51.100.2:5000 connection={3, 0} session=zq8 node_id=11111111-2222-3333-4444-555555555555 nickname=\"TestPilot_Self\" playerGEID=123456789 uptime_secs=60.5 [Team_Network]",
        gone: &[
            "192.0.2.7",
            "64000",
            "198.51.100.2",
            "5000",
            "zq8",
            "11111111",
        ],
        stays: &[
            "Player requested disconnect",
            "SC_Default",
            "\"TestPilot_Self\"",
            "playerGEID=123456789",
            "uptime_secs=60.5",
        ],
    },
    // people.rs
    Shape {
        marks: &["<SHUDEvent_OnNotification> Added notification \\\""],
        line: "[Notice] <SHUDEvent_OnNotification> Added notification \"You have joined channel 'Test Ship : TestPilot_1': \" [3] to queue.",
        gone: &[],
        stays: &["TestPilot_1", "[3] to queue."],
    },
    Shape {
        marks: &["party-launch from leader["],
        line: "<Party Launch> party-launch from leader[TestPilot_1] address[192.0.2.7]",
        gone: &["192.0.2.7"],
        stays: &["leader[TestPilot_1]"],
    },
    Shape {
        marks: &["<Vehicle Destroyed>", "(owner player ["],
        line: "[Notice] <Vehicle Destroyed> Vehicle 'TEST_Ship_000000000042' [42] class 'TEST_Ship' (owner player [1001]) destroyed: reason [Combat] level [0] -> [2] killer 'TestPilot_1' [1002]",
        gone: &[],
        stays: &["TEST_Ship_000000000042", "[1001]", "'TestPilot_1' [1002]"],
    },
    Shape {
        marks: &["<Legacy login response>", "User Login Success - Handle["],
        line: "[Notice] <Legacy login response> [CIG-net] User Login Success - Handle[TestPilot_Self] - Time[1] [Login]",
        gone: &[],
        stays: &["Handle[TestPilot_Self]"],
    },
    Shape {
        marks: &["destinations received for player ["],
        line: "<Destinations> 3 destinations received for player [TestPilot_Self]",
        gone: &[],
        stays: &["[TestPilot_Self]"],
    },
    // people.rs and logscan.rs: the account id is key, space, value.
    Shape {
        marks: &["<AccountLoginCharacterStatus_Character>", " accountId "],
        line: "[Notice] <AccountLoginCharacterStatus_Character> Character: createdAt 1 - updatedAt 2 - geid 1001 - accountId 7788 - name Test_Pilot - state STATE_CURRENT [Team_GameServices][Login]",
        gone: &["7788"],
        stays: &["geid 1001 ", "name Test_Pilot - state STATE_CURRENT"],
    },
    Shape {
        marks: &["CVehicleMovementBase::ClearDriver: Local client node ["],
        line: "[Notice] <Vehicle Control Flow> CVehicleMovementBase::ClearDriver: Local client node [1001] releasing control token for 'TEST_Ship_000000000042' [42]",
        gone: &[],
        stays: &["node [1001]", "TEST_Ship_000000000042"],
    },
    // injuries.rs
    Shape {
        marks: &["<MED BED HEAL>"],
        line: "[Notice] <MED BED HEAL> Actor: TestPilot_1 (Non-Authoritative CLIENT: TestPilot_1) | [CEntityComponentMedBed::HandleComponentEvent:1101] | -> Perform surgery event Success, med bed name: Bed_Mock_01, vehicle name: none, head: true torso: false leftArm: true rightArm: false leftLeg: false rightLeg: false [Team_X]",
        gone: &[],
        stays: &[
            "Actor: TestPilot_1 ",
            "Bed_Mock_01",
            "head: true torso: false leftArm: true",
        ],
    },
    // missions.rs
    Shape {
        marks: &["<CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId ["],
        line: "[Notice] <CLocalMissionPhaseMarker::CreateMarker> Creating objective marker: missionId [00000000-0000-0000-0000-0000000000a1], generator name [Test_Generator], contract [Test_Bounty_Easy_0], contractDefinitionId[x], objectiveId [y]",
        gone: &[M],
        stays: &["[Test_Generator]", "[Test_Bounty_Easy_0]"],
    },
    Shape {
        marks: &["<CommsNotifications> SendCommsNotification "],
        line: "[Notice] <CommsNotifications> SendCommsNotification +Missions.Organization.Navy.Tester,Missions.MissionType.Bounty,Missions.CommsNotifications.MissionAccept - [x] - Mission: [00000000-0000-0000-0000-0000000000a1], Player: TestPilot_1[1] [Team_X]",
        gone: &[M],
        stays: &["Missions.Organization.Navy.Tester", "TestPilot_1[1]"],
    },
    Shape {
        marks: &["<EndMission> Ending mission for player. MissionId["],
        line: "[Notice] <EndMission> Ending mission for player. MissionId[00000000-0000-0000-0000-0000000000a1] Player[TestPilot_1] PlayerId[1] CompletionType[Complete] Reason[Mission Ended] [Team_X]",
        gone: &[M],
        stays: &["Player[TestPilot_1]", "CompletionType[Complete]"],
    },
    Shape {
        marks: &["<MissionEnded> "],
        line: "[Notice] <MissionEnded> Received MissionEnded push message for: mission_id 00000000-0000-0000-0000-0000000000a1 - mission_state MISSION_STATE_COMPLETED [Team_X]",
        gone: &[M],
        stays: &["MISSION_STATE_COMPLETED"],
    },
    Shape {
        marks: &["<ObjectiveUpserted> "],
        line: "<ObjectiveUpserted> Received ObjectiveUpserted push message for: mission_id 00000000-0000-0000-0000-0000000000a1 - objective_id o2 - state MISSION_OBJECTIVE_STATE_INPROGRESS - created 1 - flags=ShowInLog",
        gone: &[M],
        stays: &["objective_id o2", "MISSION_OBJECTIVE_STATE_INPROGRESS"],
    },
    Shape {
        marks: &["<Player Inventory Request Complete> "],
        line: "<Player Inventory Request Complete> Request[1] for 'TestPilot_1' [1] Type[Store] Result[Failed] Item[0]",
        gone: &[],
        stays: &["'TestPilot_1' [1]", "Result[Failed]"],
    },
    Shape {
        marks: &["<Join Match> "],
        line: "[Notice] <Join Match> address[192.0.2.9] port[64092] party[00000000-0000-0000-0000-0000000000a1] type[1] [Team_X]",
        gone: &["192.0.2.9", "64092", M],
        stays: &["type[1]"],
    },
    Shape {
        marks: &["<RequestLocationInventory> "],
        line: "[Notice] <RequestLocationInventory> Player[TestPilot_1] requested inventory for Location[Test_Outpost] [Team_X][Inventory]",
        gone: &[],
        stays: &["Player[TestPilot_1]", "Location[Test_Outpost]"],
    },
    // trades.rs: the commodity's record id goes, so a cleaned line does not say what was traded.
    Shape {
        marks: &[
            "<CEntityComponentCommodityUIProvider::",
            "SendCommodityBuyRequest> ",
        ],
        line: "[Notice] <CEntityComponentCommodityUIProvider::SendCommodityBuyRequest> Sending SShopCommodityBuyRequest - playerId[1] shopId[2] shopName[SCShop_Test_Admin] kioskId[3] price[9600.000000] shopPricePerCentiSCU[1.500000] resourceGUID[00000000-0000-0000-0000-0000000000a1] autoLoading[0] quantity[6400.000000 cSCU] Cargo Box Data: boxSize[32.000000] | unitAmount[2] [Team_X]",
        gone: &[M],
        stays: &[
            "shopName[SCShop_Test_Admin]",
            "price[9600.000000]",
            "quantity[6400.000000 cSCU]",
        ],
    },
    Shape {
        marks: &["SendCommoditySellRequest> "],
        line: "[Notice] <CEntityComponentCommodityUIProvider::SendCommoditySellRequest> Sending SShopCommoditySellRequest - playerId[1] shopId[2] shopName[SCShop_Test_Admin] kioskId[3] amount[12800.000000] resourceGUID[00000000-0000-0000-0000-0000000000a1] autoLoading[0] quantity[64] transactionMode[Warehouse] Cargo Box Data:  [boxSize[32] | unitAmount[2]] [Team_X]",
        gone: &[M],
        stays: &[
            "amount[12800.000000]",
            "quantity[64]",
            "transactionMode[Warehouse]",
        ],
    },
    Shape {
        marks: &["RmToken_CommodityTransactionResponse> Commodity Transaction Response Error "],
        line: "[Error] <CEntityComponentCommodityUIProvider::RmToken_CommodityTransactionResponse> Commodity Transaction Response Error - playerId[1] result[InvalidQuantityError] type[Selling] [Team_X]",
        gone: &[],
        stays: &["result[InvalidQuantityError]", "type[Selling]"],
    },
    // signals.rs
    Shape {
        marks: &["[CSessionManager::OnClientSpawned] Spawned!"],
        line: "[Notice] <CSessionManager> [CSessionManager::OnClientSpawned] Spawned! session=zq7 [Team_X]",
        gone: &["zq7"],
        stays: &["Spawned!"],
    },
    Shape {
        marks: &[
            "<Adding non kept item [CSCActorCorpseUtils::PopulateItemPortForItemRecoveryEntitlement]",
        ],
        line: "<Adding non kept item [CSCActorCorpseUtils::PopulateItemPortForItemRecoveryEntitlement]> Item 'test_item_000000000091 - Class(test_item)'",
        gone: &[],
        stays: &[
            "<Adding non kept item [CSCActorCorpseUtils::",
            "Class(test_item)",
        ],
    },
    Shape {
        marks: &["<Local Route Guard - ", " | NOT "],
        line: "<Local Route Guard - Server Rerouted> [ItemNavigation][CL][1] | NOT AUTH | TEST_Ship_000000000042[42]|CSCItemNavigation::PostInitialize::<lambda_1>::operator ()|FinalStop=0",
        gone: &[],
        stays: &["| NOT AUTH | TEST_Ship_000000000042[42]|CSCItemNavigation::PostInitialize"],
    },
    Shape {
        marks: &["<Quantum Drive Arrived - "],
        line: "<Quantum Drive Arrived - Arrived at Final Destination> [ItemNavigation][CL][1] | NOT AUTH | TEST_Ship_000000000042|CSCItemNavigation::OnQuantumDriveArrived|Quantum Drive has arrived",
        gone: &[],
        stays: &["TEST_Ship_000000000042"],
    },
    Shape {
        marks: &[
            "<Player Requested Fuel to Quantum Target - Local>",
            "<Player Selected Quantum Target - Local>",
        ],
        line: "<Player Selected Quantum Target - Local> [ItemNavigation][CL][1] | NOT AUTH | TEST_Ship_000000000042[42]|CSCItemNavigation::OnPlayerSelectedQuantumTarget|Player has selected point LOC_test as their destination",
        gone: &[],
        stays: &["TEST_Ship_000000000042[42]", "LOC_test"],
    },
    Shape {
        marks: &["<Calculate Route", "Projected Start Location is "],
        line: "<Calculate Route> [ItemNavigation][CL][1] | NOT AUTH | TEST_Ship_000000000042[42]|CSCItemNavigation::CalculateRoute|Projected Start Location is Test Moon for route to destination LOC_test",
        gone: &[],
        stays: &["TEST_Ship_000000000042[42]", "Test Moon", "LOC_test"],
    },
    Shape {
        marks: &["<Connection Flow> CSCCommsComponent::DoEstablishCommunicationCommon:"],
        line: "<Connection Flow> CSCCommsComponent::DoEstablishCommunicationCommon: from TestPilot_Self to AImodule_ATC_Test_1",
        gone: &[],
        stays: &["TestPilot_Self", "AImodule_ATC_Test_1"],
    },
];

/// Every source file of the log's reader but [`NO_PARSER`].
const PARSERS: [(&str, &str); 25] = [
    ("injuries.rs", include_str!("../injuries.rs")),
    ("marks.rs", include_str!("../marks.rs")),
    ("missions.rs", include_str!("../missions.rs")),
    (
        "missions/backfill.rs",
        include_str!("../missions/backfill.rs"),
    ),
    (
        "missions/cooldowns.rs",
        include_str!("../missions/cooldowns.rs"),
    ),
    (
        "missions/details.rs",
        include_str!("../missions/details.rs"),
    ),
    ("missions/farm.rs", include_str!("../missions/farm.rs")),
    ("missions/health.rs", include_str!("../missions/health.rs")),
    ("missions/places.rs", include_str!("../missions/places.rs")),
    ("missions/store.rs", include_str!("../missions/store.rs")),
    (
        "missions/summary.rs",
        include_str!("../missions/summary.rs"),
    ),
    (
        "missions/tracked.rs",
        include_str!("../missions/tracked.rs"),
    ),
    ("missions/wallet.rs", include_str!("../missions/wallet.rs")),
    ("mod.rs", include_str!("../mod.rs")),
    ("people.rs", include_str!("../people.rs")),
    ("session.rs", include_str!("../session.rs")),
    ("signals.rs", include_str!("../signals.rs")),
    ("stints.rs", include_str!("../stints.rs")),
    ("trades.rs", include_str!("../trades.rs")),
    ("trades/backfill.rs", include_str!("../trades/backfill.rs")),
    ("trades/fold.rs", include_str!("../trades/fold.rs")),
    ("trades/ledger.rs", include_str!("../trades/ledger.rs")),
    ("trades/store.rs", include_str!("../trades/store.rs")),
    ("usage.rs", include_str!("../usage.rs")),
    ("watch.rs", include_str!("../watch.rs")),
];
/// Synthetic lines, this module, and the reader of the file's bytes.
const NO_PARSER: [&str; 3] = ["mock.rs", "redact.rs", "tail.rs"];

/// The code of a source file without the tests written in it, which come last.
fn code(src: &str) -> &str {
    src.split("\nmod tests {").next().unwrap()
}

/// A new file of the reader is looked at by the count tests below, or named as no parser.
#[test]
fn every_file_of_the_reader_is_looked_at() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/gamelog");
    let (mut found, mut folders) = (Vec::new(), vec![root.clone()]);
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if path.is_dir() {
                folders.push(path);
            } else if name.ends_with(".rs") && !name.starts_with("tests") {
                let path = path.strip_prefix(&root).unwrap().to_str().unwrap();
                found.push(path.replace('\\', "/"));
            }
        }
    }
    found.sort();
    let mut known: Vec<&str> = PARSERS.iter().map(|p| p.0).chain(NO_PARSER).collect();
    known.sort_unstable();
    assert_eq!(found, known);
    for (name, src) in PARSERS {
        assert!(code(src).contains("\nuse "), "{name}: its code is not read");
    }
}

const LOGSCAN: &str = include_str!("../../../../starorg-core/src/blueprints/logscan.rs");

#[test]
fn every_parsed_line_shape_is_cleaned() {
    for s in SHAPES {
        for (body, what) in [
            (s.line.to_string(), "as it is"),
            (format!("[SPAM 12]{}", s.line), "after the throttle mark"),
        ] {
            let got = red(&body);
            for gone in s.gone {
                assert!(!got.contains(gone), "{gone:?} stays, {what}: {got}");
            }
            for stays in s.stays {
                assert!(got.contains(stays), "{stays:?} is gone, {what}: {got}");
            }
        }
        for mark in s.marks {
            assert!(
                PARSERS.iter().any(|(_, src)| src.contains(mark)) || LOGSCAN.contains(mark),
                "no parser looks for {mark:?} any more"
            );
        }
    }
}

/// A parser that learns a new line needs a fixture above. Counted: the `<Tag>`s and the header
/// words in string literals of each parser, outside its tests.
#[test]
fn every_parsed_line_shape_has_a_fixture() {
    let sources = PARSERS
        .iter()
        .map(|(name, src)| (*name, *src))
        .chain([("logscan.rs", LOGSCAN)]);
    for (name, src) in sources {
        let code: String = code(src)
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .map(|l| format!("{l}\n"))
            .collect();
        // Every `"<Upper...` in the code is a line's tag.
        let mut rest = code.as_str();
        while let Some(at) = rest.find("\"<") {
            rest = &rest[at + 1..];
            let tag: String = rest
                .chars()
                .take_while(|c| !matches!(c, '>' | '"'))
                .collect();
            if tag[1..].starts_with(|c: char| c.is_ascii_uppercase()) {
                assert!(
                    SHAPES
                        .iter()
                        .any(|s| s.line.contains(&tag) || s.marks.iter().any(|m| m.contains(&tag))),
                    "{name} reads {tag:?}, which has no fixture here"
                );
            }
        }
    }
    assert_eq!(SHAPES.len(), 37);
}

/// The literals of the parsers that name a line without a tag.
#[test]
fn every_untagged_shape_has_a_fixture() {
    let find = |src: &str, call: &str| -> Vec<String> {
        let code = code(src);
        code.match_indices(call)
            .map(|(i, _)| {
                code[i + call.len()..]
                    .chars()
                    .take_while(|c| *c != '"')
                    .collect()
            })
            .collect()
    };
    // `body.strip_prefix("..")`, `between(body, "..", ..)` and `body.find("..")`.
    for (name, src) in PARSERS {
        for call in [
            "body.strip_prefix(\"",
            "between(body, \"",
            "body.find(\"",
            "body.contains(\"",
            "unquoted(body, \"",
        ] {
            for text in find(src, call) {
                let text = text.trim_end_matches('\\').to_string();
                assert!(
                    SHAPES.iter().any(
                        |s| s.line.contains(&text) || s.marks.iter().any(|m| m.contains(&text))
                    ),
                    "{name} looks for {text:?}, which is in no fixture here"
                );
            }
        }
    }
}

/// A name of several parts whose last one says nothing: the key counts where a sign follows.
#[test]
fn a_key_inside_a_longer_name_needs_a_sign() {
    for (line, want) in [
        ("x session-main=Zq7 y", "x session-main=[removed:sign-in] y"),
        (
            "x account.main: 4711 y",
            "x account.main: [removed:account] y",
        ),
        (
            "{\"account-main\": \"4711\"}",
            "{\"account-main\": \"[removed:account]\"}",
        ),
        ("x server.name=Zq7 y", "x server.name=[removed:address] y"),
        ("x session.id=Zq7 y", "x session.id=[removed:sign-in] y"),
        ("x account.id 4711 y", "x account.id [removed:account] y"),
        // As `host.name:port` has it.
        ("x session.id:4711 y", "x [removed:sign-in] y"),
        ("account # 4711", "account # [removed:account]"),
        ("User #: 4711", "User #: [removed:account]"),
        ("session id-Zq7", "session [removed:sign-in]"),
        (
            "x account.handle=TestPilot y",
            "x account.handle=TestPilot y",
        ),
        ("x session-main opened", "x session-main opened"),
        ("the user is TestPilot", "the user is TestPilot"),
        (
            "user TestPilot, user: TestPilot",
            "user TestPilot, user: TestPilot",
        ),
        ("entity id: 42, item code: 7", "entity id: 42, item code: 7"),
    ] {
        assert_eq!(red(line), want, "{line}");
    }
}

/// Of secrets made at random, with the signs base64 has, next to none is taken for a name.
#[test]
fn random_secrets_are_not_names() {
    const URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut rng = Rng(0x5ec7e7);
    for signs in [URL, STANDARD] {
        for len in [32, 43, 86] {
            let kept = (0..20_000)
                .filter(|_| {
                    let run: Vec<u8> = (0..len).map(|_| signs[rng.below(64)]).collect();
                    !secret_run(&run)
                })
                .count();
            assert!(kept <= 20, "{kept} of 20000 with {len} characters stay");
        }
    }
}

/// Made-up values of each kind, in each form and place, are in no output.
#[test]
fn nothing_planted_survives_redaction() {
    let shaped = [
        "192.0.2.77",
        "192.0.2.77:64090",
        "2001:db8:77::1",
        "[2001:db8:77::1]:64090",
        "2001:db8:77::1:64090",
        "2001:db8:77::1.64090",
        "192.0.2.77.64090",
        "192.0.2.77.64090 > 198.51.100.77.64090",
        "eyJhbGciOiJub25lIn0.eyJzdWIiOiJtYWRlLXVwIn0.c2lnbmF0dXJl",
        "f00dfeed00112233f00dfeed00112233",
        "pilot77@mail.example.org",
        "https://api.example.org/u/77?key=zz77",
        "game77.example.org:8000",
        "C:\\Users\\zq77\\",
        "C:/Users/zq77",
        "C:\\\\Users\\\\zq77\\\\f.txt",
        "Z:\\home\\zq77\\",
        "/home/zq77/",
        "/home/zq77",
        "D:\\Games 77\\Some Name 77\\StarCitizen\\LIVE",
        "D:\\Program Files (x86)\\Dave 77's Games\\StarCitizen",
        "\\\\NAS77\\Share 77\\f.txt",
        "testuser",
        "TestUser",
        "TEST-PC",
    ];
    let left = |out: &str, what: &str| {
        let low = out.to_lowercase();
        for part in [
            "77", "db8", "feed", "zq", "64090", "testuser", "test-pc", "eyj", "x86", "name",
        ] {
            assert!(!low.contains(part), "{part:?} is left of {what:?}: {out}");
        }
    };
    let places = [
        "V",
        "x V",
        "x V y",
        "x=V",
        "x: V",
        "x[V] y",
        "x(V)",
        "x{V}",
        "x \"V\" y",
        "x='V'",
        "x:V",
        "from:V y",
        "src:V",
        "face:V",
        "x|V|y",
        "x,V,y",
        "x;V",
        "\"x\":\"V\"",
        "<x> V",
        "é V é",
    ];
    for v in shaped {
        for p in places {
            left(&red(&p.replace('V', v)), v);
        }
    }
    let keyed = [
        ("token", "zq77"),
        ("auth_ticket", "zq77"),
        ("session", "zq77"),
        ("accountId", "770077"),
        ("account", "zq77"),
        ("Account Id", "770077"),
        ("account-id", "770077"),
        ("account.id", "770077"),
        ("Account Number", "770077"),
        ("User ID", "770077"),
        ("user-id", "770077"),
        ("Session ID", "zq77"),
        ("session-id", "zq77"),
        ("port", "64090"),
        ("server", "game77"),
        ("ip", "77"),
        ("password", "zq77-zq77.zq77"),
    ];
    for (k, v) in keyed {
        for form in FORMS {
            left(&red(&form.replace("%K", k).replace("%V", v)), v);
        }
        left(&red(&format!("{k} {v}")), v);
        left(&red(&format!("a - {k} {v}, b")), v);
    }
    // Several in one line, touching each other.
    left(
        &red("session token zq77 server 192.0.2.77 accountId 77 at C:\\zq77\\a b"),
        "a mixed line",
    );
    left(&red("token=[removed:code]zq77"), "text after a marker");
}

#[test]
fn header_and_unstamped_lines_are_held_back() {
    let known = known();
    for line in [
        "",
        "Log started on Fri Jan  2 03:04:05 2026",
        "Executable: C:\\Users\\x\\StarCitizen.exe",
        "Host CPU: made up",
        "  the rest of a value over two lines",
        "<Join PU> no stamp",
        "<2026-01-02> not a whole stamp",
        "<9999999999> x",
        "x <2026-01-02T03:04:05.000Z> later",
    ] {
        assert_eq!(redact(line, &known), None, "{line:?}");
    }
    assert!(redact("<2026-01-02T03:04:05.000Z>", &known).is_some());
    assert!(redact("<2026-01-02T03:04:05Z> x", &known).is_some());
}

#[test]
fn long_line_is_not_sent_cleaned() {
    let line = |n: usize| format!("{TS}{}", "ab ".repeat(n))[..n].to_string();
    assert!(redact(&line(CLEAN_MAX), &known()).is_some());
    assert_eq!(redact(&line(CLEAN_MAX + 1), &known()), None);
    assert_eq!(redact(&line(5000), &known()), None);
}

#[test]
fn redaction_keeps_names_and_shape() {
    for line in [
        "nickname=\"TestPilot_Self\" playerGEID=123456789012",
        "geid 200000000001 - name Test_Pilot - state STATE_CURRENT",
        "Player[TestPilot_1] at Location[Test_Outpost] in ship 'TEST_Freighter_Heavy_Longname_000000000001' [1]",
        "TestUser_1 met testusers and atestuser",
        "shard pub_use1b_sc_alpha_500x_12345678_010",
        "Object Container: Data/Objects/Spaceships/Ships/TEST/Freighter",
        "at 12:34:56 took 1.5s, version 5.0.1, ratio 1:2",
        "report: the transport ship is important",
        "Missions.Organization.Navy, Test.MissionType.Bounty",
        "item TEST_LaserCannon_S3_Mk2_A300i_F7CM_Area18_Heavy_Tower",
        "class TEST_MkII_SoC_McTest_AImodule_ATC_LaserCannon_Turret_01",
        "from CEntity::Add to Class::Dead",
    ] {
        assert_eq!(red(line), line);
    }
    // The marker replaces the value only.
    assert_eq!(
        red("a session=\"zq7\" nickname=\"TestPilot\" port=1, geid 5"),
        "a session=\"[removed:sign-in]\" nickname=\"TestPilot\" port=[removed:address], geid 5"
    );
}

/// A small generator, so a failure is the same on every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Lines glued from pieces that matter to the rules.
fn random_line(rng: &mut Rng) -> String {
    const PIECES: [&str; 66] = [
        "token",
        "session",
        "port",
        "accountId",
        "server",
        "Bearer",
        "handle",
        "geid",
        "=",
        ":",
        ": ",
        " ",
        " - ",
        ",",
        "[",
        "]",
        "(",
        ")",
        "{",
        "}",
        "<",
        ">",
        "\"",
        "'",
        "\\",
        "/",
        "|",
        ";",
        "@",
        ".",
        "::",
        "://",
        "C:\\",
        "/home/x",
        "192.0.2.9",
        "2001:db8::1",
        "::1",
        "00:00:5e:00:53:01",
        "eyJ.a.b",
        "0123456789abcdef0123456789abcdef",
        "testuser",
        "TestUser",
        "7654321",
        "765",
        "Subscribing",
        "player",
        "machine",
        "TEST-PC",
        "[removed:code]",
        "[removed:sign-in]",
        "[removed:",
        "removed",
        "é",
        "\u{130}",
        "\u{0}",
        "\u{fffd}",
        "11111111-2222-3333-4444-555555555555",
        "TestPilot",
        "user",
        " id",
        "id",
        "#",
        "-",
        "main",
        ".443",
        ":443",
    ];
    (0..rng.below(24))
        .map(|_| PIECES[rng.below(PIECES.len())])
        .collect()
}

#[test]
fn redact_is_idempotent() {
    let known = known();
    let mut rng = Rng(0x5eed);
    let learned = log_of(&[LOGIN]).0;
    let lines = SHAPES
        .iter()
        .map(|s| s.line.to_string())
        .chain((0..60_000).map(|_| random_line(&mut rng)));
    let mut held = 0;
    for body in lines {
        let Some(once) = redact(&format!("{TS}{body}"), &known) else {
            held += 1;
            continue;
        };
        assert_eq!(
            redact(once.as_str(), &known).as_ref(),
            Some(&once),
            "{body:?}"
        );
        // And with what a log can teach.
        let once = super::redact(&format!("{TS}{body}"), &known, &learned).expect("it settles");
        assert_eq!(
            super::redact(once.as_str(), &known, &learned).as_ref(),
            Some(&once),
            "{body:?}"
        );
    }
    // Only a line that never settles is given up.
    assert_eq!(held, 0);
}

#[test]
fn redact_never_panics() {
    let known = Known::new(["é", "İstanbul", "ßßß", "x y z", "testuser"]);
    let mut rng = Rng(0xbad5eed);
    let mut learned = Arc::default();
    for _ in 0..40_000 {
        let bytes: Vec<u8> = (0..rng.below(200)).map(|_| rng.below(256) as u8).collect();
        let body = String::from_utf8_lossy(&bytes);
        let _ = redact(&format!("{TS}{body}"), &known);
        let _ = redact(&body, &known);
        let _ = redact(&format!("{TS}{}", random_line(&mut rng)), &known);
        for line in [body.into_owned(), random_line(&mut rng)] {
            Learned::learn(&mut learned, &line);
            let _ = super::redact(&format!("{TS}{line}"), &known, &learned);
        }
    }
    assert_eq!(
        redact(&format!("{TS}in \u{130}STANBUL now"), &known)
            .unwrap()
            .as_str(),
        format!("{TS}in [removed:user] now")
    );
}

/// The worst lines of 4096 bytes stay under a fixed number of looks at a byte, and twice the
/// length costs about twice the work.
#[test]
fn redact_is_linear() {
    let known = known();
    let learned = log_of(&[LOGIN]).0;
    let steps = |piece: &str, len: usize| {
        let mut line = String::from(TS);
        while line.len() + piece.len() <= len {
            line.push_str(piece);
        }
        STEPS.with(|s| s.set(0));
        let mut told = learned.clone();
        Learned::learn(&mut told, &line);
        let _ = super::redact(&line, &known, &told);
        STEPS.with(std::cell::Cell::get)
    };
    for piece in [
        "a",
        "token",
        "token=",
        "token ",
        "token[",
        "token \"",
        "token:\"\\",
        "token(a",
        "port ",
        "[",
        "]",
        "[[]",
        "\\",
        "/",
        "/a",
        " /a",
        "/a/",
        " /a/b[",
        "C:\\",
        "C:\\(",
        "C:\\a)",
        ":",
        "::",
        "1.",
        "1:",
        "a:1",
        "a.b:1 ",
        "-",
        "0-",
        "://",
        "a://",
        "://)",
        "@",
        "a@b.",
        "testuser",
        "testuse",
        "t.",
        "eyJ.",
        "é",
        "[removed:code]",
        "[removed:",
        "token [removed:code]",
        "\"",
        "'",
        "a'",
        "session=token=",
        "\"token\":",
        "Bearer ",
        "token-",
        "token.id",
        "token id ",
        "user id ",
        "user-id ",
        "id ",
        "a:2001:db8::1 ",
        "1.2.3.4.5 ",
        "7654321 ",
        "TestUser ",
        "TestUser-",
        "TestUser          ",
        "machine TestUser ",
        "Subscribing player ",
        "Subscribing player 7 ",
        "Subscribing player [",
        "accountId ",
        "accountId[",
        "accountId{\"",
        "accountId 7654321 ",
    ] {
        let (half, full) = (steps(piece, 2048), steps(piece, 4096));
        assert!(full < 4096 * 220, "{piece:?}: {full} steps");
        assert!(
            full < half * 5 / 2 + 4096,
            "{piece:?}: {half} then {full} steps"
        );
    }
}

#[test]
fn debug_prints_a_length_only() {
    let line = redact(&format!("{TS}TestPilot was here"), &known()).unwrap();
    assert_eq!(format!("{line:?}"), "CleanLine(45 bytes)");
    assert_eq!(format!("{:?}", known()), "Known(2)");
    assert_eq!(format!("{:?}", log_of(&[LOGIN]).0), "Learned(1, 1)");
    // Too short to be told from a word.
    assert_eq!(format!("{:?}", Known::new(["pc", " ", ""])), "Known(0)");
}

/// How long a line takes; run it with `--release -- --ignored --nocapture`.
#[test]
#[ignore = "prints a time"]
fn time_of_a_line() {
    let known = known();
    let line = format!(
        "{TS}{}",
        SHAPES
            .iter()
            .find(|s| s.line.contains("<Channel Disc"))
            .unwrap()
            .line
    );
    let start = std::time::Instant::now();
    for _ in 0..20_000 {
        std::hint::black_box(redact(std::hint::black_box(&line), &known));
    }
    println!(
        "{} bytes: {:?} a line",
        line.len(),
        start.elapsed() / 20_000
    );
    // This one runs for every line of the log, with and without a plugin.
    let mut learned = Arc::default();
    let start = std::time::Instant::now();
    for _ in 0..20_000 {
        Learned::learn(&mut learned, std::hint::black_box(&line));
    }
    println!("learning: {:?} a line", start.elapsed() / 20_000);
}

/// The newest logs of a folder, cleaned as a plugin at `redacted` gets them. Prints and asserts
/// numbers only, never a value: `STARORG_REAL_LOGS=<folder> cargo test -p starorg-telemetry
/// real_logs -- --ignored --nocapture`, and `STARORG_REAL_LOGS_MAX` for more than ten.
#[test]
#[ignore = "reads the logs of the folder in STARORG_REAL_LOGS"]
fn real_logs() {
    let folder = std::env::var_os("STARORG_REAL_LOGS").expect("STARORG_REAL_LOGS is not set");
    let max = std::env::var("STARORG_REAL_LOGS_MAX").map_or(10, |n| n.parse().expect("a number"));
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .expect("the folder can be read")
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "log"))
        .map(|p| (std::fs::metadata(&p).unwrap().modified().unwrap(), p))
        .collect();
    files.sort();
    let files = &files[files.len().saturating_sub(max)..];
    assert!(!files.is_empty(), "no .log file there");
    // The hard case: this PC's user has the player's name, whatever it is called here.
    let mut total = Counts::default();
    for (_, path) in files {
        let text = std::fs::read(path).expect("the log can be read");
        total.add(&String::from_utf8_lossy(&text));
    }
    println!("{} logs: {total:#?}", files.len());
    assert!(total.sent > 0 && total.account_ids_named > 0 && total.handles_before > 0);
    let left = [
        total.account_ids_left,
        total.addresses_left,
        total.paths_left,
        total.os_names_left,
        total.handles_lost,
    ];
    assert_eq!(
        left, [0; 5],
        "ids, addresses, paths, OS names left; handles lost"
    );
}

/// Numbers of the test above.
#[derive(Debug, Default)]
struct Counts {
    lines: usize,
    held_back_start: usize,
    held_back_other: usize,
    sent: usize,
    /// Logs with a line that names the account id, and lines sent that hold it.
    account_ids_named: usize,
    account_ids_before: usize,
    account_ids_left: usize,
    addresses_before: usize,
    addresses_left: usize,
    paths_before: usize,
    paths_left: usize,
    /// The handle, spelled as the game does, from the login on.
    handles_before: usize,
    handles_kept: usize,
    handles_lost: usize,
    /// The same name before the line that tells the handle, and in other letters.
    os_names_before: usize,
    os_names_left: usize,
    markers: usize,
}

impl Counts {
    /// Looks for the values in a way of its own, not with the rules under test.
    fn add(&mut self, text: &str) {
        let after = |line: &str, marks: &[&str], end: char| {
            marks.iter().find_map(|m| {
                let rest = &line[line.find(m)? + m.len()..];
                Some(rest.split(end).next()?.trim().to_string())
            })
        };
        let logins = |line: &str| line.contains("<AccountLoginCharacterStatus_Character>");
        let account = text
            .lines()
            .filter(|l| logins(l))
            .find_map(|l| after(l, &[" accountId "], ' '));
        let handle = text
            .lines()
            .filter(|l| logins(l))
            .find_map(|l| after(l, &[" - name "], ' '));
        self.account_ids_named += usize::from(account.is_some());
        let environment = std::env::var("USER").or_else(|_| std::env::var("USERNAME"));
        let names: Vec<String> = handle.iter().cloned().chain(environment.ok()).collect();
        let known = Known::new(&names);

        let mut log = GameLog::new(false);
        let seen = Lines::default();
        log.set_tap(Some(Box::new(seen.clone())));
        log.feed_bytes(text.as_bytes());
        let mut told = false;
        for line in std::mem::take(&mut *seen.0.lock().unwrap()) {
            self.lines += 1;
            if line.is_start() {
                self.held_back_start += 1;
                continue;
            }
            let Some(clean) = line.clean(&known) else {
                self.held_back_other += 1;
                continue;
            };
            let (raw, clean) = (line.as_str(), clean.as_str());
            self.sent += 1;
            self.markers += clean.matches("[removed:").count();
            told |= logins(raw);
            if let Some(id) = &account {
                self.account_ids_before += numbers(raw, id);
                self.account_ids_left += numbers(clean, id);
            }
            self.addresses_before += addresses(raw);
            self.addresses_left += addresses(clean);
            self.paths_before += paths(raw);
            self.paths_left += paths(clean);
            for name in &names {
                let any = |s: &str| words(&s.to_lowercase(), &name.to_lowercase());
                let exact = |s: &str| handle.as_ref().map_or(0, |h| words(s, h));
                let (before, kept) = if told {
                    (exact(raw), exact(clean))
                } else {
                    (0, 0)
                };
                self.os_names_before += any(raw) - before.min(any(raw));
                self.os_names_left += any(clean) - kept.min(any(clean));
            }
            if told && let Some(h) = &handle {
                let (before, kept) = (words(raw, h), words(clean, h));
                self.handles_before += before;
                self.handles_kept += kept;
                self.handles_lost += before - kept.min(before);
            }
        }
    }
}

/// Every line as the reader hands it out.
#[derive(Debug, Default, Clone)]
struct Lines(Arc<std::sync::Mutex<Vec<RawLine>>>);

impl LineTap for Lines {
    fn line(&mut self, line: &RawLine, _: Option<i64>, _: &[LogEvent]) {
        self.0.lock().unwrap().push(line.clone());
    }
    fn end(&mut self, _: &[LogEvent]) {}
    fn reset(&mut self) {}
}

fn count(s: &str, what: &str, part: fn(char) -> bool) -> usize {
    s.match_indices(what)
        .filter(|(i, _)| !s[..*i].ends_with(part) && !s[i + what.len()..].starts_with(part))
        .count()
}
fn numbers(s: &str, id: &str) -> usize {
    count(s, id, |c| c.is_ascii_digit())
}
fn words(s: &str, name: &str) -> usize {
    count(s, name, |c| c.is_alphanumeric() || c == '_')
}
/// IPv4 addresses, and values of `address[` and `port[`. The space before them: a lift
/// of the game is called `...Spaceport[1]`.
fn addresses(s: &str) -> usize {
    s.split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter(|w| w.trim_matches('.').parse::<Ipv4Addr>().is_ok())
        .count()
        + [" address[", " port[", "Addr="]
            .iter()
            .flat_map(|k| s.match_indices(k).map(|(i, _)| &s[i + k.len()..]))
            .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
            .count()
}
/// Drive letters with a separator, and the folders people's names stand in.
fn paths(s: &str) -> usize {
    let drives = s.as_bytes().windows(4).filter(|w| {
        !w[0].is_ascii_alphanumeric()
            && w[1].is_ascii_alphabetic()
            && w[2] == b':'
            && matches!(w[3], b'\\' | b'/')
    });
    let low = s.to_lowercase().replace('\\', "/");
    drives.count() + low.matches("/users/").count() + low.matches("/home/").count()
}
