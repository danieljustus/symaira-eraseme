//! The stored mail account: precedence over the environment, what goes into the
//! file and the keyring, and the explanations of a failed test mail. Every
//! keyring is in memory and every server is local.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use symeraseme_core::config::ConfigContext;
use symeraseme_core::email::account::{
    ACCOUNT_FILE, KEYRING_SERVICE, PasswordInput, account_path, read_account, remove_account,
    save_account, send_test_mail, view,
};
use symeraseme_core::email::config::{
    load_smtp_config_for, load_smtp_config_from, load_smtp_config_with,
};
use symeraseme_core::email::smtp::SmtpConfig;
use symeraseme_core::identity::{KeyringBackend, KeyringError};
use time::OffsetDateTime;

const SECRET: &str = "dummy-mail-password";
const NEW_SECRET: &str = "dummy-second-password";
const HOST: &str = "smtp.example.test";
const USER: &str = "me@example.test";
/// The keyring account: user name and server.
const ENTRY: &str = "me@example.test@smtp.example.test";

#[derive(Default)]
struct Keyring {
    entries: Mutex<HashMap<(String, String), String>>,
    reads: Mutex<usize>,
    /// A file to look at, and what it held when an entry was deleted.
    watch: Mutex<Option<PathBuf>>,
    seen_at_delete: Mutex<Vec<String>>,
}

impl Keyring {
    fn stored(&self, account: &str) -> Option<String> {
        self.entries
            .lock()
            .unwrap()
            .get(&(KEYRING_SERVICE.to_owned(), account.to_owned()))
            .cloned()
    }
}

impl KeyringBackend for Keyring {
    fn get(&self, service: &str, username: &str) -> Result<Option<String>, KeyringError> {
        *self.reads.lock().unwrap() += 1;
        Ok(self
            .entries
            .lock()
            .unwrap()
            .get(&(service.to_owned(), username.to_owned()))
            .cloned())
    }

    fn set(&self, service: &str, username: &str, value: &str) -> Result<(), KeyringError> {
        self.entries
            .lock()
            .unwrap()
            .insert((service.to_owned(), username.to_owned()), value.to_owned());
        Ok(())
    }

    fn delete(&self, service: &str, username: &str) -> Result<(), KeyringError> {
        if let Some(path) = self.watch.lock().unwrap().as_ref() {
            self.seen_at_delete
                .lock()
                .unwrap()
                .push(fs::read_to_string(path).unwrap_or_default());
        }
        self.entries
            .lock()
            .unwrap()
            .remove(&(service.to_owned(), username.to_owned()));
        Ok(())
    }
}

fn environment(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn account_file() -> (tempfile::TempDir, PathBuf) {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(ACCOUNT_FILE);
    (root, path)
}

fn store(path: &Path, keyring: &Keyring) {
    save_account(
        path,
        keyring,
        HOST,
        587,
        USER,
        None,
        PasswordInput::Store(SECRET),
    )
    .unwrap();
}

fn load(path: &Path, keyring: &Keyring) -> SmtpConfig {
    load_smtp_config_from(&BTreeMap::new(), path, keyring)
        .unwrap()
        .expect("account")
}

#[test]
fn the_environment_decides_alone_and_untouched() {
    let (_root, path) = account_file();
    let keyring = Keyring::default();
    store(&path, &keyring);
    let reads = *keyring.reads.lock().unwrap();
    let variables = environment(&[
        ("SYMERASEME_SMTP_HOST", "smtp.environment.test"),
        ("SYMERASEME_SMTP_USER", "environment@example.test"),
        ("SYMERASEME_SMTP_PASSWORD", "dummy-environment-password"),
    ]);
    let chosen = load_smtp_config_from(&variables, &path, &keyring)
        .unwrap()
        .unwrap();
    let expected = load_smtp_config_with(&variables).unwrap().unwrap();
    assert_eq!(
        (chosen.host, chosen.port, chosen.username, chosen.from),
        (
            expected.host,
            expected.port,
            expected.username,
            expected.from
        )
    );
    assert!(chosen.password == expected.password && chosen.use_tls == expected.use_tls);
    assert_eq!(*keyring.reads.lock().unwrap(), reads);
    // A broken file cannot disturb the variables.
    fs::write(&path, "not toml [").unwrap();
    assert!(load_smtp_config_from(&variables, &path, &keyring).is_ok());
}

#[test]
fn the_account_file_is_used_without_variables_and_nothing_is_mixed() {
    let (_root, path) = account_file();
    let keyring = Keyring::default();
    assert!(
        load_smtp_config_from(&BTreeMap::new(), &path, &keyring)
            .unwrap()
            .is_none()
    );
    store(&path, &keyring);
    // Variables without a host lend the account neither user nor password.
    let strays = environment(&[
        ("SYMERASEME_SMTP_HOST", ""),
        ("SYMERASEME_SMTP_USER", "environment@example.test"),
        ("SYMERASEME_SMTP_PASSWORD", "dummy-environment-password"),
    ]);
    let config = load_smtp_config_from(&strays, &path, &keyring)
        .unwrap()
        .unwrap();
    assert_eq!(
        (config.host.as_str(), config.port, config.username.as_str()),
        (HOST, 587, USER)
    );
    assert_eq!(config.from, USER);
    assert!(config.use_tls);
    assert!(config.password == SECRET, "password from the keyring");
}

#[test]
fn the_password_is_in_the_keyring_and_never_in_the_file() {
    let (root, path) = account_file();
    let keyring = Keyring::default();
    store(&path, &keyring);
    let text = fs::read_to_string(&path).unwrap();
    assert!(!text.contains(SECRET));
    assert!(!text.contains("password"));
    assert!(keyring.stored(ENTRY).as_deref() == Some(SECRET));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let names = fs::read_dir(root.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(names, [ACCOUNT_FILE], "no temporary file is left");
    let shown = serde_json::to_string(&view(&BTreeMap::new(), &path).unwrap()).unwrap();
    assert!(!shown.contains(SECRET));
    assert!(shown.contains(r#""source":"account""#));
    assert!(shown.contains(r#""encryption":"starttls""#));
    assert!(shown.contains(r#""password":"keychain""#));
}

#[test]
fn a_changed_server_or_user_needs_the_password_again() {
    let (_root, path) = account_file();
    let keyring = Keyring::default();
    store(&path, &keyring);
    let before = fs::read_to_string(&path).unwrap();
    for (host, user) in [("other.example.test", USER), (HOST, "other@example.test")] {
        let error =
            save_account(&path, &keyring, host, 587, user, None, PasswordInput::Keep).unwrap_err();
        assert!(error.contains("password is required"), "{error}");
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
    }
    let kept = save_account(
        &path,
        &keyring,
        HOST,
        465,
        USER,
        Some("Sender@example.test"),
        PasswordInput::Keep,
    )
    .unwrap();
    assert_eq!(
        (kept.port, kept.from.as_str()),
        (465, "Sender@example.test")
    );
    assert!(load(&path, &keyring).password == SECRET);
    let shown = view(&BTreeMap::new(), &path).unwrap();
    assert_eq!(shown.encryption, Some("tls"));
}

#[test]
fn an_unused_entry_goes_only_after_the_new_file_is_there() {
    let (_root, path) = account_file();
    let keyring = Keyring::default();
    store(&path, &keyring);
    *keyring.watch.lock().unwrap() = Some(path.clone());
    // Another server, then another user name: each leaves one entry behind.
    let mut previous = ENTRY.to_owned();
    for (host, user) in [
        ("other.example.test", USER),
        ("other.example.test", "new@example.test"),
    ] {
        save_account(
            &path,
            &keyring,
            host,
            587,
            user,
            None,
            PasswordInput::Store(NEW_SECRET),
        )
        .unwrap();
        let entry = format!("{user}@{host}");
        assert!(keyring.stored(&previous).is_none(), "{previous} is left");
        assert!(keyring.stored(&entry).as_deref() == Some(NEW_SECRET));
        assert_eq!(keyring.entries.lock().unwrap().len(), 1);
        let at_delete = keyring.seen_at_delete.lock().unwrap().pop().unwrap();
        assert!(
            at_delete.contains(host) && at_delete.contains(user),
            "the old entry went before the new file was in place"
        );
        previous = entry;
    }
    save_account(
        &path,
        &keyring,
        "other.example.test",
        587,
        "new@example.test",
        None,
        PasswordInput::Reference("env://MAIL_SECRET"),
    )
    .unwrap();
    assert!(keyring.entries.lock().unwrap().is_empty());
    let config = load_smtp_config_from(&environment(&[("MAIL_SECRET", SECRET)]), &path, &keyring)
        .unwrap()
        .unwrap();
    assert!(config.password == SECRET);
    let shown = serde_json::to_string(&view(&BTreeMap::new(), &path).unwrap()).unwrap();
    assert!(shown.contains(r#""password":"reference""#));
    assert!(!shown.contains("MAIL_SECRET"));
}

#[cfg(unix)]
#[test]
fn a_failed_file_write_restores_the_keyring() {
    use std::os::unix::fs::PermissionsExt;
    let (root, path) = account_file();
    let keyring = Keyring::default();
    store(&path, &keyring);
    let before = fs::read_to_string(&path).unwrap();
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let replaced = save_account(
        &path,
        &keyring,
        HOST,
        587,
        USER,
        None,
        PasswordInput::Store(NEW_SECRET),
    );
    let added = save_account(
        &path,
        &keyring,
        "other.example.test",
        587,
        USER,
        None,
        PasswordInput::Store(NEW_SECRET),
    );
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
    for result in [replaced, added] {
        let error = result.unwrap_err();
        assert!(error.contains("cannot be written"), "{error}");
        assert!(!error.contains(NEW_SECRET));
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    assert!(keyring.stored(ENTRY).as_deref() == Some(SECRET));
    assert_eq!(keyring.entries.lock().unwrap().len(), 1);
}

#[test]
fn invalid_input_changes_nothing() {
    let (_root, path) = account_file();
    let keyring = Keyring::default();
    let save = |host: &str, port: i64, user: &str, from: Option<&str>, secret| {
        save_account(&path, &keyring, host, port, user, from, secret)
    };
    let store = PasswordInput::Store(SECRET);
    for error in [
        save("", 587, USER, None, store),
        save("a\nb", 587, USER, None, store),
        save(HOST, 0, USER, None, store),
        save(HOST, 65536, USER, None, store),
        save("user@smtp.example.test", 587, USER, None, store),
        save(HOST, 587, "", None, store),
        save(HOST, 587, "me\0@example.test", None, store),
        save(HOST, 587, "login-name", None, store),
        save(HOST, 587, USER, Some("Me <me@example.test>"), store),
        save(HOST, 587, USER, None, PasswordInput::Store("  ")),
        save(HOST, 587, USER, None, PasswordInput::Store("a\nb")),
        save(HOST, 587, USER, None, PasswordInput::Reference(SECRET)),
        save(HOST, 587, USER, None, PasswordInput::Keep),
    ] {
        let error = error.unwrap_err();
        assert!(!error.contains(SECRET), "a refusal must not show the value");
    }
    assert!(!path.exists());
    assert!(keyring.entries.lock().unwrap().is_empty());
}

#[test]
fn a_bad_file_names_the_field_and_never_the_value() {
    let (_root, path) = account_file();
    let base = "host = \"smtp.example.test\"\nport = 587\nusername = \"me@example.test\"\nfrom = \"me@example.test\"\n";
    for (content, field) in [
        (
            base.replace("\"smtp.example.test\"", "\"a@smtp.example.test\""),
            "`host`",
        ),
        (format!("{base}password = \"{SECRET}\"\n"), "`password`"),
        (format!("{base}password = 4711\n"), "`password`"),
        (format!("{base}tls = false\n"), "`tls`"),
        (base.replace("587", "70000"), "`port`"),
        (
            base.replace("from = \"me@example.test\"", "from = \"me\""),
            "`from`",
        ),
        (format!("{base}password = \"{SECRET}\n"), "not valid TOML"),
    ] {
        fs::write(&path, content).unwrap();
        let error = read_account(&path).unwrap_err();
        assert!(error.contains(field), "{field} is not named");
        assert!(!error.contains(SECRET), "the value of {field} is shown");
    }
    fs::write(
        &path,
        base.replace("smtp.example.test", "127.0.0.1") + "tls = false\n",
    )
    .unwrap();
    assert!(!read_account(&path).unwrap().unwrap().use_tls);
}

#[test]
fn remove_deletes_file_and_entry_and_nothing_stored_is_fine() {
    let (_root, path) = account_file();
    let keyring = Keyring::default();
    assert_eq!(remove_account(&path, &keyring), Ok(false));
    store(&path, &keyring);
    assert_eq!(remove_account(&path, &keyring), Ok(true));
    assert!(!path.exists());
    assert!(keyring.entries.lock().unwrap().is_empty());
    // A file with a broken field still releases its entry.
    store(&path, &keyring);
    let broken = fs::read_to_string(&path).unwrap().replace("587", "70000");
    fs::write(&path, broken).unwrap();
    assert_eq!(remove_account(&path, &keyring), Ok(true));
    assert!(keyring.entries.lock().unwrap().is_empty());
}

#[test]
fn a_missing_keyring_entry_is_explained() {
    let (_root, path) = account_file();
    let keyring = Keyring::default();
    store(&path, &keyring);
    keyring.delete(KEYRING_SERVICE, ENTRY).unwrap();
    let error = load_smtp_config_from(&BTreeMap::new(), &path, &keyring).unwrap_err();
    assert!(error.contains("holds no password"), "{error}");
}

#[test]
fn the_context_names_the_data_directory_never_the_working_directory() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let working = root.path().join("working");
    fs::create_dir_all(&working).unwrap();
    let context = ConfigContext::new(
        root.path().join("home"),
        &working,
        environment(&[
            ("SYMERASEME_DATA_DIR", data.to_str().unwrap()),
            ("MAIL_SECRET", SECRET),
        ]),
    );
    let path = account_path(&context).unwrap();
    assert_eq!(path, data.join(ACCOUNT_FILE));
    assert!(load_smtp_config_for(&context).unwrap().is_none());
    fs::write(working.join(ACCOUNT_FILE), "host = \"planted\"\n").unwrap();
    assert!(load_smtp_config_for(&context).unwrap().is_none());
    // A reference never touches the keyring, so this is safe on any machine.
    save_account(
        &path,
        &Keyring::default(),
        HOST,
        465,
        USER,
        None,
        PasswordInput::Reference("env://MAIL_SECRET"),
    )
    .unwrap();
    let config = load_smtp_config_for(&context).unwrap().unwrap();
    assert_eq!((config.host.as_str(), config.port), (HOST, 465));
}

/// One transaction with a plain server on 127.0.0.1.
fn server(auth: &'static str, sender: &'static str) -> (u16, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let (socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut io = BufReader::new(socket);
        let mut seen = Vec::new();
        let _ = io.get_mut().write_all(b"220 ready\r\n");
        let mut data = false;
        loop {
            let mut line = String::new();
            if io.read_line(&mut line).unwrap_or(0) == 0 {
                return seen;
            }
            seen.push(line.clone());
            let reply = if data {
                if line != ".\r\n" {
                    continue;
                }
                data = false;
                "250 stored"
            } else {
                match line.split_whitespace().next().unwrap_or("") {
                    "EHLO" => "250-localhost\r\n250 AUTH PLAIN",
                    "AUTH" => auth,
                    "*" => "501 aborted",
                    "MAIL" => sender,
                    "RCPT" => "250 ok",
                    "DATA" => {
                        data = true;
                        "354 go on"
                    }
                    "QUIT" => "221 bye",
                    _ => "500 what",
                }
            };
            let _ = io.get_mut().write_all(format!("{reply}\r\n").as_bytes());
        }
    });
    (port, handle)
}

fn local(port: u16) -> SmtpConfig {
    SmtpConfig {
        host: "127.0.0.1".into(),
        port: i64::from(port),
        username: USER.into(),
        password: SECRET.into(),
        use_tls: false,
        from: USER.into(),
        timeout: Duration::from_secs(5),
        oauth2: None,
    }
}

#[test]
fn a_test_mail_goes_to_the_own_address() {
    let (port, peer) = server("235 ok", "250 ok");
    let report = send_test_mail(local(port), OffsetDateTime::now_utc()).unwrap();
    assert!(report.sent && report.reason.is_none(), "{}", report.detail);
    assert_eq!(report.to, USER);
    let seen = peer.join().unwrap().concat();
    assert_eq!(seen.matches("RCPT TO:").count(), 1);
    assert!(seen.contains(&format!("RCPT TO:<{USER}>")));
}

#[test]
fn a_failed_test_mail_says_why() {
    for (auth, sender, reason, words) in [
        ("535 5.7.8 rejected", "250 ok", "auth", "app password"),
        ("534 5.7.9 more", "250 ok", "auth", "app password"),
        ("235 ok", "530 5.7.0 first", "auth", "app password"),
        ("235 ok", "553 5.1.8 no", "sender", "as sender"),
        ("454 4.7.0 later", "250 ok", "other", "did not accept"),
    ] {
        let (port, peer) = server(auth, sender);
        let report = send_test_mail(local(port), OffsetDateTime::now_utc()).unwrap();
        assert!(!report.sent);
        assert_eq!(report.reason, Some(reason), "{}", report.detail);
        assert!(report.detail.contains(words), "{}", report.detail);
        assert!(!report.detail.contains(SECRET));
        peer.join().unwrap();
    }

    // Nobody listens on a port that was just released.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let report = send_test_mail(local(port), OffsetDateTime::now_utc()).unwrap();
    assert_eq!(report.reason, Some("unreachable"), "{}", report.detail);
    assert!(
        report.detail.contains(&format!("127.0.0.1 on port {port}")),
        "{}",
        report.detail
    );

    let (port, peer) = server("235 ok", "250 ok");
    let mut encrypted = local(port);
    encrypted.use_tls = true;
    let report = send_test_mail(encrypted, OffsetDateTime::now_utc()).unwrap();
    assert_eq!(report.reason, Some("tls"), "{}", report.detail);
    peer.join().unwrap();

    // Connected, but no greeting ever arrives.
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut waiting = local(silent.local_addr().unwrap().port());
    waiting.timeout = Duration::from_millis(300);
    let report = send_test_mail(waiting, OffsetDateTime::now_utc()).unwrap();
    assert_eq!(report.reason, Some("timeout"), "{}", report.detail);
}

/// Somebody who can change the file but not read the keychain names another
/// server: the password must not follow, and nothing connects there.
#[test]
fn a_server_changed_in_the_file_gets_no_password_and_no_connection() {
    let (_root, path) = account_file();
    let keyring = Keyring::default();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = i64::from(listener.local_addr().unwrap().port());
    save_account(
        &path,
        &keyring,
        HOST,
        port,
        USER,
        None,
        PasswordInput::Store(SECRET),
    )
    .unwrap();
    let edited = fs::read_to_string(&path)
        .unwrap()
        .replace(HOST, "127.0.0.1")
        + "tls = false\n";
    fs::write(&path, edited).unwrap();

    let loaded = load_smtp_config_from(&BTreeMap::new(), &path, &keyring);
    let error = match loaded {
        Ok(Some(config)) => {
            let _ = send_test_mail(config, OffsetDateTime::now_utc());
            panic!("the password of another server was handed out");
        }
        other => other.map(|_| ()).unwrap_err(),
    };
    assert!(error.contains("holds no password"), "{error}");
    assert!(!error.contains(SECRET));
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "a connection was opened"
    );
}

/// Server names are not case sensitive, so the entry is found again.
#[test]
fn the_keyring_account_takes_the_server_in_lower_case() {
    let (_root, path) = account_file();
    let keyring = Keyring::default();
    save_account(
        &path,
        &keyring,
        "SMTP.Example.Test",
        587,
        USER,
        None,
        PasswordInput::Store(SECRET),
    )
    .unwrap();
    assert!(keyring.stored(ENTRY).as_deref() == Some(SECRET));
    assert!(load(&path, &keyring).password == SECRET);
}
