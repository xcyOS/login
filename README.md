# xcyOS-login

`xcy-login`, the login screen of xcyOS: a [greetd](https://sr.ht/~kennylevinsen/greetd/) greeter
that draws itself with the xcyshell pixel face: a big clock, your wallpaper under a veil, the users
to pick from, sessions, keyboard layouts and power buttons. The password goes to greetd only and is
wiped from memory right after. It works with any session in `wayland-sessions`.

![xcy-login](assets/pixel.png)

## What it does

- Starts in tens of milliseconds, a dissolve to black when you log in, no text flashing on the tty.
- Every monitor gets the face; the field is on the one with the keyboard. Screens go dark after a
  few idle minutes.
- Remembers who logged in last and with which session.
- Falls back by itself: when the greeter cannot show twice in a row, greetd's text greeter
  (agreety) takes the next login, so a broken driver never locks you out.
- Refuses to ask for a password when it cannot turn off core dumps and ptrace for itself.

## On xcyOS

The package manager installs it with the desktop (`xbps-install xcy-login`) and `xcy` makes greetd
the login manager under runit. The greeter compositor is niri for now; running it on xcywm is the
next step.

`greet-session` is what greetd starts; the log is `/var/lib/xcy-login/log/greet.log`.

## Try it without logging out

```sh
xcy-login --demo           # no greetd; the password is «xcyshell», Esc leaves
xcy-login shot -o DIR      # every state as PNG, no Wayland needed
```

## Build

```sh
cargo build --release
cargo test --release
```

The renderer is `xcyshell-px` from [xcyshell](https://github.com/xcycx/xcyshell) at a pinned
commit. The other xcyOS apps live in [xcyOS-apps](https://github.com/xcycx/xcyOS-apps).

## Credits

Forked from [neri-greet](https://github.com/HamzaAkramv15/neri-greet) by Hamza Akram, itself a fork
of [yami-greet](https://github.com/Trendorin/yami-greet) by Trendorin; the full history is kept.
Fonts: Tiny5 and DotGothic16 under the SIL Open Font License (`fonts/`). MIT, see
[LICENSE](LICENSE) and [NOTICE](NOTICE).
