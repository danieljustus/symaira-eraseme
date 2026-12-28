//! What real mail servers send, which the Go oracle's scripted server never did.
//! The greetings were read from the public servers on 2026-12-28, the other
//! responses from a local Dovecot 2.4.5.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread::JoinHandle;
use symeraseme_core::email::hwm::{HwmStore as _, MemoryHwmStore};
use symeraseme_core::email::imap::ImapDialer;
use symeraseme_core::email::session::{ImapDialer as _, ImapSession};
use symeraseme_core::email::types::ImapConfig;
use symeraseme_core::email::{InboxStore, poll_inbox};
use symeraseme_core::storage::Store;
use time::macros::datetime;

const DOVECOT: &str = "* OK [CAPABILITY IMAP4rev1 SASL-IR LOGIN-REFERRALS ID ENABLE IDLE LITERAL+ AUTH=PLAIN] Dovecot ready.";
const LOGIN: &str = "{tag} OK Logged in\r\n";
const EXAMINE: &str =
    "* 2 EXISTS\r\n* OK [UIDVALIDITY 9] UIDs valid\r\n{tag} OK [READ-ONLY] Examine completed.\r\n";

/// Answers the commands of one connection in order and returns them untagged.
fn serve(greeting: &str, answers: &[&str]) -> (ImapConfig, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = ImapConfig {
        host: "127.0.0.1".to_owned(),
        port: i64::from(listener.local_addr().unwrap().port()),
        username: "alice".to_owned(),
        password: "secret".to_owned(),
        use_tls: false,
        timeout_seconds: 5,
        allow_insecure_cleartext_auth: true,
        ..ImapConfig::default()
    };
    let greeting = format!("{greeting}\r\n");
    let capability = "* CAPABILITY IMAP4rev1\r\n{tag} OK done\r\n";
    let answers: Vec<String> = std::iter::once(&capability)
        .chain(answers)
        .map(|answer| (*answer).to_owned())
        .collect();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream.write_all(greeting.as_bytes()).unwrap();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
        let mut commands = Vec::new();
        for answer in answers {
            let Some(Ok(line)) = lines.next() else { break };
            let (tag, command) = line.split_once(' ').unwrap();
            stream
                .write_all(answer.replace("{tag}", tag).as_bytes())
                .unwrap();
            commands.push(command.to_owned());
        }
        commands
    });
    (config, server)
}

fn dial(config: &ImapConfig) -> Box<dyn ImapSession> {
    ImapDialer::new().dial(config).expect("the server is ready")
}

fn fetch_answer(head: &str, header: &str, tail: &str) -> String {
    format!(
        "* 1 FETCH ({head} BODY[HEADER]<0> {{{}}}\r\n{header} {tail}\r\n{{tag}} OK Fetch completed.\r\n",
        header.len()
    )
}

#[test]
fn greetings_of_real_servers_are_accepted() {
    for greeting in [
        "* OK Gimap ready for requests from 192.0.2.1 cdcc0902adbc2",
        "* OK [CAPABILITY IMAP4rev1 CHILDREN ENABLE ID IDLE] IMAP server ready H mieue049",
        "* OK [CAPABILITY XAPPLEPUSHSERVICE IMAP4 IMAP4rev1 SASL-IR] (2646B41) p00-iscream",
        "* OK Microsoft Exchange IMAP4 service ready. dfc64391",
        "* OK IMAP4 ready",
        DOVECOT,
    ] {
        let (config, server) = serve(greeting, &[LOGIN]);
        dial(&config);
        assert_eq!(server.join().unwrap()[1], "LOGIN \"alice\" \"secret\"");
    }
    for greeting in ["* BYE Too many connections", "220 mail.example.com ESMTP"] {
        let (config, _server) = serve(greeting, &[]);
        let error = ImapDialer::new().dial(&config).err().expect(greeting);
        assert!(error.contains("unexpected greeting"), "{error}");
    }
}

#[test]
fn login_escapes_quotes_and_backslashes() {
    let (mut config, server) = serve(DOVECOT, &[LOGIN]);
    config.password = r#"a "b\c"#.to_owned();
    dial(&config);
    assert_eq!(server.join().unwrap()[1], r#"LOGIN "alice" "a \"b\\c""#);
}

#[test]
fn the_search_window_reaches_the_server_and_a_refusal_is_an_error() {
    let (config, server) = serve(DOVECOT, &[LOGIN, "* SEARCH 7\r\n{tag} OK done\r\n"]);
    let since = datetime!(2026-12-04 23:30 UTC);
    let uids = dial(&config).search_uid("5:*", Some(since)).unwrap();
    assert_eq!(uids, [7]);
    let search = server.join().unwrap().pop().unwrap();
    assert!(search.ends_with("UID 5:* SINCE 4-Dec-2026"), "{search}");

    let (config, _server) = serve(
        DOVECOT,
        &[LOGIN, "{tag} BAD Command Argument Error. 11\r\n"],
    );
    let error = dial(&config).search_uid("1:*", None).unwrap_err();
    assert!(error.contains("Command Argument Error"), "{error}");
}

/// Whoever polls once a month would otherwise lose the replies between the last
/// poll and the start of the window.
#[test]
fn the_window_only_bounds_the_first_poll_of_a_folder() {
    let state = MemoryHwmStore::new();
    for (last_uid, window) in [(0, true), (7, false)] {
        state.set("127.0.0.1", "INBOX", 9, last_uid).unwrap();
        let (mut config, server) =
            serve(DOVECOT, &[LOGIN, EXAMINE, "* SEARCH\r\n{tag} OK done\r\n"]);
        config.since_days = 14;
        let polled = poll_inbox(&config, &ImapDialer::new(), &state);
        assert_eq!(polled, Ok(None));
        let search = server.join().unwrap().pop().unwrap();
        assert_eq!(search.contains(" SINCE "), window, "{search}");
    }
}

/// The Go version kept one mark per host. Ignoring it would search the window
/// only and lose the replies between its last poll and the window.
#[test]
fn the_first_login_continues_the_mark_of_the_go_version() {
    let directory = tempfile::tempdir().unwrap();
    let store = Store::open(directory.path().join("symeraseme.db")).unwrap();
    let insert =
        "INSERT INTO imap_state (host, folder, uid_validity, last_uid) VALUES (?1, ?2, 9, ?3)";
    for (host, folder, last_uid) in [
        ("mail.example", "INBOX", 500),
        ("other.mail.example", "INBOX", 1),
        ("mail.example", "Spam", 20),
    ] {
        store
            .connection()
            .execute(insert, (host, folder, last_uid))
            .unwrap();
    }
    let alice = InboxStore {
        store: &store,
        account: "alice@mail.example",
    };
    let bob = InboxStore {
        store: &store,
        account: "bob",
    };
    let at = |last_uid| Ok((Some(9), Some(last_uid)));
    assert_eq!(alice.get("mail.example", "INBOX"), at(500));
    alice.set("mail.example", "INBOX", 9, 510).unwrap();
    assert_eq!(alice.get("mail.example", "INBOX"), at(510));
    // It was one mailbox's mark, so a second login starts on its own.
    assert_eq!(bob.get("mail.example", "INBOX"), Ok((None, None)));
    assert_eq!(bob.get("mail.example", "Spam"), at(20));
    assert_eq!(bob.get("other.mail.example", "INBOX"), at(1));
}

#[test]
fn a_huge_window_is_searched_and_a_huge_port_is_refused() {
    let (mut config, server) = serve(DOVECOT, &[LOGIN, EXAMINE, "* SEARCH\r\n{tag} OK done\r\n"]);
    config.since_days = i64::MAX;
    let polled = poll_inbox(&config, &ImapDialer::new(), &MemoryHwmStore::new());
    assert_eq!(polled, Ok(None));
    let search = server.join().unwrap().pop().unwrap();
    assert!(search.contains(" SINCE "), "{search}");

    // Cut to 16 bits, the login would go to another service of that host.
    config.port = 65_536 + 993;
    let error = ImapDialer::new().dial(&config).err().unwrap();
    assert!(error.contains("port is outside TCP range"), "{error}");
}

#[test]
fn mail_content_is_never_read_as_protocol() {
    let header = "Subject: BODY[TEXT] {5} UID 99 FLAGS (\\Deleted)\r\n\r\n";
    let answer = fetch_answer(
        "FLAGS (\\Seen) INTERNALDATE \" 7-Dec-2026 08:00:00 -0500\"",
        header,
        "BODY[TEXT]<0> {4}\r\nbody UID 1)",
    );
    let (config, server) = serve(DOVECOT, &[LOGIN, &answer]);
    let message = dial(&config).fetch(&[1]).unwrap().remove(0);
    assert_eq!(message.uid, 1);
    assert_eq!(message.flags, Some(vec!["\\Seen".to_owned()]));
    assert_eq!(message.header, header.as_bytes());
    assert_eq!(message.body, b"body");
    assert_eq!(message.internal_date, Some(datetime!(2026-12-07 08:00 -5)));
    // A bounded request, so one large mail cannot fail every poll.
    let fetch = server.join().unwrap().pop().unwrap();
    assert!(fetch.contains("BODY.PEEK[TEXT]<0.65536>"), "{fetch}");

    for (section, body) in [("\"a \\\"b\\\\\"", &b"a \"b\\"[..]), ("NIL", b"")] {
        let answer = fetch_answer("UID 1", header, &format!("BODY[TEXT]<0> {section})"));
        let (config, _server) = serve(DOVECOT, &[LOGIN, &answer]);
        assert_eq!(dial(&config).fetch(&[1]).unwrap()[0].body, body);
    }
}

#[test]
fn an_unreadable_mail_or_an_old_one_does_not_stop_the_poll() {
    let broken = "no colon in this header line\r\n\r\n";
    let answer = fetch_answer("UID 3 FLAGS ()", broken, "BODY[TEXT]<0> {0}\r\n)");
    // `4:*` also names the newest mail when it is older than UID 4.
    let answers = [LOGIN, EXAMINE, "* SEARCH 3\r\n{tag} OK done\r\n", &answer];
    let state = MemoryHwmStore::new();
    let (config, _server) = serve(DOVECOT, &answers);
    let messages = poll_inbox(&config, &ImapDialer::new(), &state).unwrap();
    assert_eq!(messages.unwrap()[0].id, "3");

    let (next, _server) = serve(DOVECOT, &answers);
    assert_eq!(poll_inbox(&next, &ImapDialer::new(), &state), Ok(None));
}
