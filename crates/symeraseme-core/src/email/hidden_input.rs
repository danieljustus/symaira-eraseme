//! A terminal that does not show what is typed.

use nix::sys::termios::{LocalFlags, SetArg, Termios, tcgetattr, tcsetattr};
use std::io::stdin;

/// Hides the input of the terminal on standard input until it is dropped.
// ponytail: Ctrl-C ends the program without the drop. Interactive shells set
// the echo again for their prompt; add a signal handler if one does not.
pub struct HiddenInput(Termios);

impl HiddenInput {
    pub fn start() -> Result<Self, String> {
        let hide = || {
            let before = tcgetattr(stdin())?;
            let mut hidden = before.clone();
            hidden.local_flags.remove(LocalFlags::ECHO);
            tcsetattr(stdin(), SetArg::TCSAFLUSH, &hidden)?;
            Ok(Self(before))
        };
        hide().map_err(|_: nix::Error| "cannot hide the password input".to_owned())
    }
}

impl Drop for HiddenInput {
    fn drop(&mut self) {
        let _ = tcsetattr(stdin(), SetArg::TCSAFLUSH, &self.0);
        // The line break that was typed is hidden too.
        eprintln!();
    }
}
