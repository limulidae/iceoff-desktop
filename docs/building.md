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

The first build takes several minutes. iceoff opens with a document to try things on; it keeps what you write by itself. To write in a file of your own choosing, name it: `cargo run --release -- letter.iceoff`.

The tests run without a window:

```sh
cargo test -p iceoff-doc -p iceoff-typeset
```
