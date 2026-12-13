# xcyOS login

`xcy-login`, the login screen of xcyOS: a [greetd](https://sr.ht/~kennylevinsen/greetd/) greeter
that draws itself with the yarro pixel face: a big clock, your wallpaper under a veil, the users
to pick from, sessions, keyboard layouts and power buttons. The password goes to greetd only and is
wiped from memory right after. It works with any session in `wayland-sessions`.

## What it does

- Starts in tens of milliseconds, a dissolve to black when you log in, no text flashing on the tty.
- Every monitor gets the face; the field is on the one with the keyboard. Screens go dark after a
  few idle minutes.
- Remembers who logged in last and with which session; for a first login it preselects the
  system's desktop from `/etc/xcyos/session.conf` (syndr on the xcyOS premier image).
- Falls back by itself: when the greeter cannot show twice in a row, greetd's text greeter
  (agreety) takes the next login, so a broken driver never locks you out.
- Refuses to ask for a password when it cannot turn off core dumps and ptrace for itself.

## On xcyOS

The package manager installs it (`xbps-install xcy-login`) and `xcy greeter` makes it greetd's
greeter under runit. The login screen runs inside its own [syndr](https://github.com/xcyOS/syndr),
started with a config written at every start (`xcy-login syndr`): no bindings at all, no XWayland,
nothing started but the login screen. Without syndr it uses niri the same way (`xcy-login kdl`);
`XCY_LOGIN_WM=niri` picks niri on purpose. Needs syndr 0.22.1.6 or newer: the config turns off
syndr's own XDG autostart (`xdg_autostart = "off"`), so no autostart entry runs as the greeter
account, and `power-off-monitors` darkens idle screens.

It is the login screen of the xcyOS premier image (syndr, yarro, xcy-login); the mainstream image
keeps tuigreet. The package depends on `xcyos-greetd`, which creates the `_greeter` account its
state and log directories belong to.

`greet-session` is what greetd starts; the log is `/var/lib/xcy-login/log/greet.log`.

## Try it without logging out

```sh
xcy-login --demo           # no greetd; the password is «yarro», Esc leaves
xcy-login shot -o DIR      # every state as PNG, no Wayland needed
```

## Build

```sh
cargo build --release
cargo test --release
```

The renderer is `yarro-px` from [yarro](https://github.com/xcyOS/yarro) at a pinned
commit. The other xcyOS apps live in [xcyOS apps](https://github.com/xcyOS/apps).

## Credits

Forked from [neri-greet](https://github.com/HamzaAkramv15/neri-greet) by Hamza Akram, itself a fork
of [yami-greet](https://github.com/Trendorin/yami-greet) by Trendorin; the full history is kept.
Fonts: Tiny5 and DotGothic16 under the SIL Open Font License (`fonts/`). MIT, see
[LICENSE](LICENSE) and [NOTICE](NOTICE).
