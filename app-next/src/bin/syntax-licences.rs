//! Writes the licences of the syntax definitions and themes syntect carries
//! (nsh's colouring of rendered Markdown, through two-face) as Markdown, for
//! the app's notices: cargo-about lists two-face itself, not what it embeds.
//! `make-app.sh` runs it; it is not part of the app.

fn main() {
    print!("{}", two_face::acknowledgement::listing().to_md());
}
