# Origin and attribution

This MPL-2.0 library retains the history of the
[tui-lipan engine](https://github.com/tui-lipan/tui-lipan/tree/9ebf3c3d336835adc4c13b026de904a9fc45effe/crates/lipan-vt)
from its extraction as a package. Earlier grid and replay work lives in that
repository. Git subtree extraction changes commit IDs.

The streaming decoder implements VT control syntax in safe Rust. Development
used vte 0.15 as a behavioral reference for transitions, parameter limits,
malformed UTF-8 and DEC Special Graphics. The old engine and vte run only
in separate qualification or benchmark packages. See the
[vte project](https://github.com/alacritty/vte) and its MIT and Apache-2.0 licenses.

The benchmark harness and recorded streams came from
[tui-lipan](https://github.com/tui-lipan/tui-lipan/tree/9ebf3c3d336835adc4c13b026de904a9fc45effe/benches/standalone-vt).
Adjacent TOML files record capture details. Synthetic workloads follow
[Rio](https://github.com/raphamorim/rio). Alacritty, Ghostty and Rio are
separate benchmark dependencies. See the benchmark workspace lockfile and
the respective upstream projects for versions and licensing.
