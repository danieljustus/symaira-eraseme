//! Narrow, explicit override for the post-cutover addition `mail-account`
//! (#1494) to the frozen root `--help` and bash completion outputs.
//!
//! The recorded Go surface stays untouched history. Only the added command row
//! and the added completion functions are inserted; all other bytes remain as
//! recorded.

const MANUAL_TASKS_ROW: &str = "  manual-tasks       manual-tasks commands\n";
const MAIL_ACCOUNT_ROW: &str = "  mail-account       Manage the mail account that sends requests\n";

const FIRST_FUNCTION_AFTER: &str = "_symeraseme_manual-tasks_cleanup()\n{";
const ROOT_COMMAND_AFTER: &str = "    commands+=(\"manual-tasks\")\n";
const ROOT_COMMAND: &str = "    commands+=(\"mail-account\")\n";

const FUNCTIONS: &str = r#"_symeraseme_mail-account_remove()
{
    last_command="symeraseme_mail-account_remove"

    command_aliases=()

    commands=()

    flags=()
    two_word_flags=()
    local_nonpersistent_flags=()
    flags_with_completion=()
    flags_completion=()

    flags+=("--output=")
    two_word_flags+=("--output")

    must_have_one_flag=()
    must_have_one_noun=()
    noun_aliases=()
}

_symeraseme_mail-account_set()
{
    last_command="symeraseme_mail-account_set"

    command_aliases=()

    commands=()

    flags=()
    two_word_flags=()
    local_nonpersistent_flags=()
    flags_with_completion=()
    flags_completion=()

    flags+=("--from=")
    two_word_flags+=("--from")
    local_nonpersistent_flags+=("--from")
    local_nonpersistent_flags+=("--from=")
    flags+=("--host=")
    two_word_flags+=("--host")
    local_nonpersistent_flags+=("--host")
    local_nonpersistent_flags+=("--host=")
    flags+=("--password-ref=")
    two_word_flags+=("--password-ref")
    local_nonpersistent_flags+=("--password-ref")
    local_nonpersistent_flags+=("--password-ref=")
    flags+=("--password-stdin")
    local_nonpersistent_flags+=("--password-stdin")
    flags+=("--port=")
    two_word_flags+=("--port")
    local_nonpersistent_flags+=("--port")
    local_nonpersistent_flags+=("--port=")
    flags+=("--username=")
    two_word_flags+=("--username")
    local_nonpersistent_flags+=("--username")
    local_nonpersistent_flags+=("--username=")
    flags+=("--output=")
    two_word_flags+=("--output")

    must_have_one_flag=()
    must_have_one_noun=()
    noun_aliases=()
}

_symeraseme_mail-account_show()
{
    last_command="symeraseme_mail-account_show"

    command_aliases=()

    commands=()

    flags=()
    two_word_flags=()
    local_nonpersistent_flags=()
    flags_with_completion=()
    flags_completion=()

    flags+=("--output=")
    two_word_flags+=("--output")

    must_have_one_flag=()
    must_have_one_noun=()
    noun_aliases=()
}

_symeraseme_mail-account_test()
{
    last_command="symeraseme_mail-account_test"

    command_aliases=()

    commands=()

    flags=()
    two_word_flags=()
    local_nonpersistent_flags=()
    flags_with_completion=()
    flags_completion=()

    flags+=("--output=")
    two_word_flags+=("--output")

    must_have_one_flag=()
    must_have_one_noun=()
    noun_aliases=()
}

_symeraseme_mail-account()
{
    last_command="symeraseme_mail-account"

    command_aliases=()

    commands=()
    commands+=("remove")
    commands+=("set")
    commands+=("show")
    commands+=("test")

    flags=()
    two_word_flags=()
    local_nonpersistent_flags=()
    flags_with_completion=()
    flags_completion=()

    flags+=("--output=")
    two_word_flags+=("--output")

    must_have_one_flag=()
    must_have_one_noun=()
    noun_aliases=()
}

"#;

fn insert_before(text: &str, anchor: &str, addition: &str) -> String {
    assert_eq!(text.matches(anchor).count(), 1, "one {anchor:?}");
    text.replacen(anchor, &format!("{addition}{anchor}"), 1)
}

/// Inserts the `mail-account` row into the recorded root help.
pub fn root_help(recorded: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(recorded).expect("recorded root help is UTF-8");
    insert_before(text, MANUAL_TASKS_ROW, MAIL_ACCOUNT_ROW).into_bytes()
}

/// Inserts the `mail-account` functions and root command into the recorded
/// bash completion. The other shells' scripts name no command and stay as they
/// are.
pub fn bash_completion(recorded: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(recorded) else {
        return recorded.to_vec();
    };
    if !text.contains(FIRST_FUNCTION_AFTER) {
        return recorded.to_vec();
    }
    let text = insert_before(text, FIRST_FUNCTION_AFTER, FUNCTIONS);
    insert_before(&text, ROOT_COMMAND_AFTER, ROOT_COMMAND).into_bytes()
}

#[test]
fn inserts_only_at_the_named_places() {
    assert_eq!(
        root_help(MANUAL_TASKS_ROW.as_bytes()),
        format!("{MAIL_ACCOUNT_ROW}{MANUAL_TASKS_ROW}").into_bytes()
    );
    assert_eq!(
        bash_completion(b"#compdef symeraseme\n"),
        b"#compdef symeraseme\n"
    );
}
