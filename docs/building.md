# Building iceoff

You need [Rust](https://rustup.rs), 1.95 or later.

On **Windows** install the Visual Studio Build Tools with “Desktop development with C++”. On a **Mac** install Xcode. On **Linux** you need a compiler and the headers of the window system; on Ubuntu:

```sh
sudo apt install clang cmake pkg-config libfontconfig-dev libssl-dev libwayland-dev libx11-xcb-dev libxkbcommon-x11-dev
```

Then, in this folder:

```sh
cargo run --release
```

The first build takes several minutes. iceoff opens with an empty page and keeps what you write by itself. To write in a file of your own choosing, name it: `cargo run --release -- letter.iceoff`.

The tests run without a window:

```sh
cargo test -p iceoff-doc -p iceoff-typeset
```

## Packing

`ICEOFF_BUILD` tells a build when it was made, in minutes since 1970. Without it iceoff takes itself for one that is being worked on: it neither offers to install itself nor looks for a new one. `pack/linux.sh`, `pack/mac.sh` and `pack/latest.py` say at their top how they are used.
