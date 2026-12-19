//! Replay binary terminal output from stdin, ignoring requests for host services.
use lipan_vt::Terminal;
use std::io::{self, Read};

fn main() -> io::Result<()> {
    let mut vt = Terminal::new(24, 80, 1000);
    let mut input = io::stdin().lock();
    let mut buf = [0; 8192];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        vt.feed(&buf[..n]);
        // The recording is untrusted. Discard clipboard requests.
        drop(vt.drain_clipboard_events());
    }
    vt.flush_sync(|_| {});
    println!("{}", vt.text());
    Ok(())
}
