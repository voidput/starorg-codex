//! `installed.toml`, the package folders and the check at load
//! (`docs/plans/specs/plugin-sandbox.md` sections 13 and 16).

use std::path::{Path, PathBuf};

use starorg_plugin_api::{PluginId, Version};

use crate::installed::{
    Given, Installed, InstalledEntry, InstalledError, MAX_CAPABILITIES, MAX_CAPABILITY_CHARS,
    Origin, PACKAGE_FILE, install, installed_path, load, package_dir, time_text, uninstall,
};
use crate::package::{KeyId, Package, PackageError, Signer, read_package};
use crate::package_tests::{PACKAGE, SIG, expected, keys};

fn v(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn id() -> PluginId {
    PluginId::parse("com.example.lights").unwrap()
}

fn package() -> Package {
    read_package(PACKAGE, SIG, &expected(), &keys()).unwrap()
}

fn caps() -> Vec<String> {
    vec!["net".into(), "storage".into(), "net".into()]
}

fn entry(version: &str) -> InstalledEntry {
    InstalledEntry {
        version: v(version),
        sha256: [9; 32],
        signer: Signer::StarOrg {
            key_id: KeyId::parse("00112233445566FF").unwrap(),
        },
        given: given(&[]),
    }
}

/// 2026-12-29T18:04:05Z.
const THEN: u64 = 1_798_567_445;

fn given(caps: &[String]) -> Given {
    Given {
        capabilities: caps.to_vec(),
        off: Vec::new(),
        origin: Origin::Index,
        listed: true,
        installed_at: THEN,
        data_limit: (caps.iter().any(|c| c.starts_with("data:"))).then_some(1),
    }
}

/// A data folder inside a parent the test can walk, so a write outside it would show.
fn data_dir() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    std::fs::create_dir(&data).unwrap();
    (root, data)
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        out.push(p.clone());
        if e.file_type().unwrap().is_dir() {
            walk(&p, out);
        }
    }
}

#[test]
fn install_load_and_uninstall() {
    let (_root, data) = data_dir();
    let mut installed = Installed::read(&data).unwrap();
    assert_eq!(installed, Installed::default());
    install(&data, &mut installed, &package(), given(&caps())).unwrap();

    let got = installed.get(&id()).unwrap().clone();
    assert_eq!(got.version, v("1.2.0"));
    assert_eq!(got.sha256, crate::package::sha256(PACKAGE));
    assert_eq!(got.given.capabilities, ["net", "storage"]);
    assert_eq!(installed.floor(&id()), Some(v("1.2.0")));
    // What was written reads back the same.
    assert_eq!(Installed::read(&data).unwrap(), installed);

    let loaded = load(&data, &installed, &id()).unwrap();
    assert_eq!(loaded.sha256, got.sha256);
    let dir = package_dir(&data, &id(), v("1.2.0"));
    assert_eq!(std::fs::read(dir.join(PACKAGE_FILE)).unwrap(), PACKAGE);
    assert!(dir.join("assets/icon.svg").is_file());

    uninstall(&data, &mut installed, &id()).unwrap();
    assert!(installed.get(&id()).is_none());
    assert!(!data.join("plugins/packages/com.example.lights").exists());
    assert_eq!(
        load(&data, &installed, &id()).unwrap_err(),
        InstalledError::NotInstalled
    );
    assert_eq!(
        uninstall(&data, &mut installed, &id()).unwrap_err(),
        InstalledError::NotInstalled
    );
}

#[test]
fn an_update_removes_the_old_version_folder() {
    let (_root, data) = data_dir();
    let old = data.join("plugins/packages/com.example.lights/1.0.0");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join(PACKAGE_FILE), b"old").unwrap();
    let mut installed = Installed::default();
    installed.record(id(), entry("1.0.0")).unwrap();
    install(&data, &mut installed, &package(), given(&[])).unwrap();
    assert!(!old.exists());
    assert_eq!(installed.get(&id()).unwrap().version, v("1.2.0"));
    assert!(load(&data, &installed, &id()).is_ok());
}

#[test]
fn every_written_path_is_under_data() {
    let (root, data) = data_dir();
    let mut installed = Installed::default();
    install(&data, &mut installed, &package(), given(&caps())).unwrap();
    // A second install of the same version writes nothing else either.
    install(&data, &mut installed, &package(), given(&caps())).unwrap();
    let mut all = Vec::new();
    walk(root.path(), &mut all);
    for p in &all {
        assert!(p.starts_with(&data), "{p:?} is outside the data folder");
    }
    let mut got: Vec<String> = all
        .iter()
        .filter(|p| **p != data)
        .map(|p| {
            p.strip_prefix(&data)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    got.sort();
    let mut want: Vec<String> = [
        "plugins",
        "plugins/installed.toml",
        "plugins/packages",
        "plugins/packages/com.example.lights",
        "plugins/packages/com.example.lights/1.2.0",
        "plugins/packages/com.example.lights/1.2.0/package.scplugin",
        "plugins/packages/com.example.lights/1.2.0/plugin.toml",
        "plugins/packages/com.example.lights/1.2.0/plugin.wasm",
        "plugins/packages/com.example.lights/1.2.0/LICENSE",
        "plugins/packages/com.example.lights/1.2.0/THIRD_PARTY_NOTICES.md",
        "plugins/packages/com.example.lights/1.2.0/assets",
        "plugins/packages/com.example.lights/1.2.0/assets/icon.svg",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    want.sort();
    assert_eq!(got, want);

    uninstall(&data, &mut installed, &id()).unwrap();
    let mut all = Vec::new();
    walk(root.path(), &mut all);
    for p in &all {
        assert!(p.starts_with(&data), "{p:?} is outside the data folder");
    }
}

/// A folder of the layout replaced by a link to somewhere outside: refused, nothing written
/// there.
#[cfg(unix)]
#[test]
fn every_written_path_is_under_data_with_a_planted_link() {
    for planted in [
        "plugins",
        "plugins/packages",
        "plugins/packages/com.example.lights",
    ] {
        let (root, data) = data_dir();
        let outside = root.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        let at = data.join(planted);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&outside, &at).unwrap();
        let mut installed = Installed::default();
        assert_eq!(
            install(&data, &mut installed, &package(), given(&[])).unwrap_err(),
            InstalledError::NotUnderData,
            "{planted}"
        );
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0, "{planted}");
        assert_eq!(installed, Installed::default());
    }
    // installed.toml itself a link: not written through, not read.
    let (root, data) = data_dir();
    let outside = root.path().join("outside.toml");
    std::fs::write(&outside, b"made up").unwrap();
    std::fs::create_dir(data.join("plugins")).unwrap();
    std::os::unix::fs::symlink(&outside, installed_path(&data)).unwrap();
    let mut installed = Installed::default();
    assert_eq!(
        install(&data, &mut installed, &package(), given(&[])).unwrap_err(),
        InstalledError::NotUnderData
    );
    assert_eq!(std::fs::read(&outside).unwrap(), b"made up");
    assert_eq!(
        Installed::read(&data).unwrap_err(),
        InstalledError::NotUnderData
    );
}

#[test]
fn changed_file_after_install() {
    type Change = fn(&Path, &Path);
    let changes: [(&str, Change); 8] = [
        ("wasm changed", |dir, _| {
            std::fs::write(dir.join("plugin.wasm"), b"\0asm\x01\0\0\x01").unwrap()
        }),
        ("manifest changed", |dir, _| {
            std::fs::write(dir.join("plugin.toml"), b"[plugin]\n").unwrap()
        }),
        ("package changed", |dir, _| {
            let mut b = std::fs::read(dir.join(PACKAGE_FILE)).unwrap();
            if let Some(x) = b.last_mut() {
                *x ^= 1;
            }
            std::fs::write(dir.join(PACKAGE_FILE), b).unwrap()
        }),
        ("file removed", |dir, _| {
            std::fs::remove_file(dir.join("LICENSE")).unwrap()
        }),
        ("icon removed", |dir, _| {
            std::fs::remove_dir_all(dir.join("assets")).unwrap()
        }),
        ("file added", |dir, _| {
            std::fs::write(dir.join("extra.wasm"), b"x").unwrap()
        }),
        ("file added in assets", |dir, _| {
            std::fs::write(dir.join("assets/other.svg"), b"x").unwrap()
        }),
        ("hash in installed.toml changed", |_, data| {
            let path = installed_path(data);
            let text = std::fs::read_to_string(&path).unwrap();
            let hash = crate::package::hex(&crate::package::sha256(PACKAGE));
            std::fs::write(&path, text.replace(&hash, &"0".repeat(64))).unwrap()
        }),
    ];
    for (what, change) in changes {
        let (_root, data) = data_dir();
        let mut installed = Installed::default();
        install(&data, &mut installed, &package(), given(&[])).unwrap();
        assert!(load(&data, &installed, &id()).is_ok(), "{what}");
        change(&package_dir(&data, &id(), v("1.2.0")), &data);
        let installed = Installed::read(&data).unwrap();
        assert_eq!(
            load(&data, &installed, &id()).unwrap_err(),
            InstalledError::ChangedFile,
            "{what}"
        );
    }
}

#[cfg(unix)]
#[test]
fn changed_file_after_install_by_a_link() {
    let (root, data) = data_dir();
    let mut installed = Installed::default();
    install(&data, &mut installed, &package(), given(&[])).unwrap();
    let dir = package_dir(&data, &id(), v("1.2.0"));
    let outside = root.path().join("plugin.wasm");
    std::fs::copy(dir.join("plugin.wasm"), &outside).unwrap();
    std::fs::remove_file(dir.join("plugin.wasm")).unwrap();
    std::os::unix::fs::symlink(&outside, dir.join("plugin.wasm")).unwrap();
    assert_eq!(
        load(&data, &installed, &id()).unwrap_err(),
        InstalledError::ChangedFile
    );
}

#[test]
fn lower_version() {
    let (_root, data) = data_dir();
    let mut installed = Installed::default();
    installed.record(id(), entry("1.3.0")).unwrap();
    // The installer refuses it and writes nothing.
    assert_eq!(
        install(&data, &mut installed, &package(), given(&[])).unwrap_err(),
        InstalledError::LowerVersion
    );
    assert!(!data.join("plugins").exists());
    // And the reader with the floor as its minimum.
    let mut e = expected();
    e.minimum = installed.floor(&id()).unwrap();
    assert_eq!(
        read_package(PACKAGE, SIG, &e, &keys()).unwrap_err(),
        PackageError::LowerVersion
    );
    // A record below the floor is refused too.
    assert_eq!(
        installed.record(id(), entry("1.2.9")).unwrap_err(),
        InstalledError::LowerVersion
    );
}

#[test]
fn lower_after_removal() {
    let (_root, data) = data_dir();
    let mut installed = Installed::default();
    installed.record(id(), entry("1.3.0")).unwrap();
    installed.write(&data).unwrap();
    uninstall(&data, &mut installed, &id()).unwrap();

    // The floor stays in the file after removal.
    let mut installed = Installed::read(&data).unwrap();
    assert!(installed.get(&id()).is_none());
    assert_eq!(installed.floor(&id()), Some(v("1.3.0")));
    assert_eq!(
        install(&data, &mut installed, &package(), given(&[])).unwrap_err(),
        InstalledError::LowerVersion
    );
    let mut e = expected();
    e.minimum = installed.floor(&id()).unwrap();
    assert_eq!(
        read_package(PACKAGE, SIG, &e, &keys()).unwrap_err(),
        PackageError::LowerVersion
    );

    // A reinstall of the version removed is allowed.
    let (_root, data) = data_dir();
    let mut installed = Installed::default();
    install(&data, &mut installed, &package(), given(&[])).unwrap();
    uninstall(&data, &mut installed, &id()).unwrap();
    let mut installed = Installed::read(&data).unwrap();
    assert_eq!(installed.floor(&id()), Some(v("1.2.0")));
    install(&data, &mut installed, &package(), given(&[])).unwrap();
}

/// Spec 22.5.
#[test]
fn installed_toml_format_3() {
    let hash = "ab".repeat(32);
    let good = format!(
        "format = 3\n\n[plugin.\"com.example.lights\"]\nversion = \"1.2.0\"\n\
         sha256 = \"{hash}\"\nsigner = \"00112233445566FF\"\norigin = \"file\"\n\
         listed = false\ninstalled_at = \"2026-12-29T18:04:05Z\"\n\
         capabilities = [\"data:1024\", \"log:events\"]\noff = [\"log:events\"]\n\
         data_limit = 512\n\n[seen.\"com.example.floor\"]\nversion = \"3.0.0\"\n\
         listed = false\n\n[seen.\"com.example.gone\"]\nversion = \"2.0.0\"\n\
         sha256 = \"{hash}\"\nlisted = true\n\n[seen.\"com.example.lights\"]\n\
         version = \"1.2.0\"\nsha256 = \"{hash}\"\nlisted = false\n"
    );
    let parsed = Installed::parse(&good).unwrap();
    assert_eq!(parsed.to_toml(), good);
    let e = parsed.get(&id()).unwrap();
    assert_eq!(e.given.installed_at, THEN);
    assert_eq!(e.given.origin, Origin::File);
    assert_eq!(e.given.data_limit, Some(512));
    assert_eq!(e.on(), ["data:1024"]);
    let gone = PluginId::parse("com.example.gone").unwrap();
    assert_eq!(parsed.floor(&gone), Some(v("2.0.0")));

    let swap = |from: &str, to: &str| {
        let bad = good.replacen(from, to, 1);
        assert_ne!(bad, good, "{from}");
        bad
    };
    let bad = [
        String::new(),
        "format = 4\n".to_string(),
        // Formats 1 and 2 have no reader: no shipped build wrote them.
        swap("format = 3", "format = 2"),
        "format = 1\n".to_string(),
        format!(
            "format = 1\n[plugin.\"com.example.lights\"]\nversion = \"1.2.0\"\n\
             sha256 = \"{hash}\"\ncapabilities = []\n[seen]\n\"com.example.lights\" = \"1.2.0\"\n"
        ),
        swap("format = 3", "format = 3\nextra = 1"),
        swap("origin", "from"),
        swap("listed = false\ninstalled_at", "installed_at"),
        swap("listed = false", "listed = \"no\""),
        swap("listed = false", "listed = false\nnote = 1"),
        swap("\"file\"", "\"chat\""),
        swap("00112233445566FF", "00112233445566ff"),
        swap("00112233445566FF", "0011"),
        swap(&hash, "AB"),
        swap(&hash, &"AB".repeat(32)),
        // Other bytes than the floor's under the floor's version.
        swap(&hash, &"cd".repeat(32)),
        swap("2026-12-29T18", "2026-12-29 18"),
        swap("2026-12-29", "2026-02-30"),
        swap("18:04:05", "24:04:05"),
        swap("off = [\"log:events\"]", "off = [\"log:raw\"]"),
        swap("data_limit = 512\n", ""),
        swap("data_limit = 512", "data_limit = -1"),
        swap("\"data:1024\", ", ""),
        swap("\"log:events\"", "\"Log:events\""),
        swap("version = \"1.2.0\"", "version = \"1.2\""),
        // Above its floor.
        swap("version = \"1.2.0\"", "version = \"1.3.0\""),
        swap(
            "[seen.\"com.example.lights\"]",
            "[seen.\"com.example.other\"]",
        ),
        swap("[plugin.\"com.example.lights\"]", "[plugin.\"lights\"]"),
        "not toml [".to_string(),
    ];
    for text in bad {
        assert_eq!(
            Installed::parse(&text).unwrap_err(),
            InstalledError::Corrupt,
            "{text}"
        );
    }
}

/// Spec 22.15: under its slot's id, with who signed it, and without a floor of its own.
#[test]
fn a_private_entry_round_trips() {
    let good = format!(
        "format = 3\n\n[plugin.\"tools.starorg.private1\"]\nversion = \"1.2.0\"\n\
         sha256 = \"{}\"\nsigner = \"private:00112233445566FF\"\norigin = \"private\"\n\
         listed = false\ninstalled_at = \"2026-12-29T18:04:05Z\"\ncapabilities = []\noff = []\n",
        "ab".repeat(32)
    );
    let parsed = Installed::parse(&good).unwrap();
    assert_eq!(parsed.to_toml(), good);
    let slot = PluginId::parse("tools.starorg.private1").unwrap();
    let key_id = KeyId::parse("00112233445566FF").unwrap();
    assert_eq!(
        parsed.get(&slot).unwrap().signer,
        Signer::Private { key_id }
    );
    assert_eq!(parsed.floor(&slot), None);
    for (from, to) in [
        ("private:0011", "0011"),
        ("private:0011", "other:0011"),
        ("origin = \"private\"", "origin = \"file\""),
        ("listed = false", "listed = true"),
    ] {
        let bad = good.replace(from, to);
        assert_ne!(bad, good);
        assert_eq!(Installed::parse(&bad), Err(InstalledError::Corrupt), "{to}");
    }
}

#[test]
fn times_are_written_as_dates() {
    for (unix, text) in [
        (0, "1970-01-01T00:00:00Z"),
        (951_782_399, "2000-02-28T23:59:59Z"),
        (951_782_400, "2000-02-29T00:00:00Z"),
        (THEN, "2026-12-29T18:04:05Z"),
        (4_102_444_800, "2100-01-01T00:00:00Z"),
        (u64::MAX, "9999-12-31T23:59:59Z"),
    ] {
        assert_eq!(time_text(unix), text);
    }
}

/// One version is one file, also after a removal; only a copy the list never had gives way.
#[test]
fn same_version_other_bytes() {
    let other = |listed: bool, byte: u8| {
        let mut e = entry("1.2.0");
        e.sha256 = [byte; 32];
        e.given.listed = listed;
        e
    };
    let mut i = Installed::default();
    i.record(id(), other(true, 1)).unwrap();
    i.record(id(), other(true, 1)).unwrap();
    for listed in [true, false] {
        assert_eq!(
            i.record(id(), other(listed, 2)).unwrap_err(),
            InstalledError::OtherBytes
        );
    }
    i.forget(&id());
    assert_eq!(
        i.record(id(), other(true, 2)).unwrap_err(),
        InstalledError::OtherBytes
    );

    let mut i = Installed::default();
    i.record(id(), other(false, 1)).unwrap();
    assert_eq!(
        i.record(id(), other(false, 2)).unwrap_err(),
        InstalledError::OtherBytes
    );
    i.forget(&id());
    i.record(id(), other(true, 2)).unwrap();
    // From here on the listed bytes are the version's.
    assert_eq!(
        i.record(id(), other(true, 1)).unwrap_err(),
        InstalledError::OtherBytes
    );
    // A copy that was listed once stays one.
    i.record(id(), other(false, 2)).unwrap();
    assert_eq!(
        i.record(id(), other(true, 3)).unwrap_err(),
        InstalledError::OtherBytes
    );
}

#[test]
fn a_corrupt_or_huge_installed_toml_is_refused() {
    let (_root, data) = data_dir();
    std::fs::create_dir(data.join("plugins")).unwrap();
    std::fs::write(installed_path(&data), b"planted = [").unwrap();
    let e = Installed::read(&data).unwrap_err();
    assert_eq!(e, InstalledError::Corrupt);
    assert!(!e.to_string().contains("planted"));
    std::fs::write(
        installed_path(&data),
        vec![b'#'; crate::installed::MAX_INSTALLED_FILE as usize + 1],
    )
    .unwrap();
    assert_eq!(Installed::read(&data).unwrap_err(), InstalledError::TooBig);
}

/// The longest grant string and the largest list a manifest can ask for: written, read back,
/// and what the runner and the `start` event take. A new key without a line in
/// `Granted::asked` shows here as a count that does not fit.
#[test]
fn longest_grant_string_reads_back() {
    use crate::sandbox::{Granted, grants};
    use starorg_plugin_api::manifest::{MAX_NET, MAX_NET_PREFIX};
    use starorg_plugin_api::{Manifest, wasm};

    let label = "h".repeat(63);
    let nets: Vec<String> = (0..MAX_NET)
        .map(|n| {
            let host = format!(
                "{label}.{label}.{label}.{n:0>57}.org",
                n = format!("a{n:02}")
            );
            assert_eq!(host.len(), 253);
            // Every kind of character a prefix may have.
            format!("\"{host}/{:~<126}/\"", "In/a!$&'()*+,;=:@_-.x")
        })
        .collect();
    let m = Manifest::parse(&format!(
        "[plugin]\nid = \"com.example.lights\"\nname = \"L\"\ndescription = \"L.\"\n\
         version = \"1.0.0\"\napi = \"1\"\nkind = [\"sink\"]\n[capabilities]\n\
         net = [{}]\nlog = \"redacted\"\nstorage = \"16MiB\"\nteam = true\nsign_in = true\n\
         data = \"10240MiB\"\nvalues = 32\nmemory = \"64MiB\"\n\
         content = [\"looks\", \"panels\", \"mfds\"]\nshared = [\"frame\", \"signals\", \"session\", \"help\"]\n\
         user_origin = [\"ws\", \"auth\"]\nsecrets = [\"token\", \"door\"]\n",
        nets.join(", ")
    ))
    .unwrap();
    let asked = Granted::asked(&m);
    // 48 hosts, 16 others: every place there is.
    assert_eq!(asked.len(), MAX_NET + 16);
    assert!(asked.len() <= MAX_CAPABILITIES);
    let longest = asked.iter().map(String::len).max().unwrap();
    assert_eq!(longest, "net:".len() + 253 + MAX_NET_PREFIX);
    // The same with the name `net_ws` still fits.
    assert!(longest + 3 <= MAX_CAPABILITY_CHARS);
    assert_eq!(
        (MAX_CAPABILITIES, MAX_CAPABILITY_CHARS),
        (wasm::MAX_GRANTS, wasm::MAX_GRANT)
    );

    let (_root, data) = data_dir();
    let mut installed = Installed::read(&data).unwrap();
    install(&data, &mut installed, &package(), given(&asked)).unwrap();
    let back = Installed::read(&data).unwrap();
    let got = &back.get(&id()).unwrap().given.capabilities;
    let mut want = asked.clone();
    want.sort();
    assert_eq!(got, &want);
    let granted = Granted::parse(got).unwrap();
    assert_eq!(granted.asked_by(&m), Ok(()));
    assert_eq!(granted.log(), Some(grants::LogGrant::Redacted));
    assert_eq!(granted.net().count(), MAX_NET);
}

#[test]
fn bad_capabilities_are_refused() {
    let (_root, data) = data_dir();
    let mut installed = Installed::default();
    for caps in [
        vec![String::new()],
        vec!["Net".to_string()],
        vec!["a\"b".to_string()],
        vec!["Net:api.example.org".to_string()],
        vec!["net:a\\b".to_string()],
        vec!["net:a b".to_string()],
        vec!["net:\u{e9}".to_string()],
        vec!["x".repeat(MAX_CAPABILITY_CHARS + 1)],
        (0..65).map(|i| format!("c{i}")).collect(),
    ] {
        assert_eq!(
            install(&data, &mut installed, &package(), given(&caps)).unwrap_err(),
            InstalledError::BadCapability
        );
    }
    assert_eq!(installed, Installed::default());
}
