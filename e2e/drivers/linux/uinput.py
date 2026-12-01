"""The desktop driver's keyboard: one uinput device that types into whatever
has focus in the logged-in session, the way a USB keyboard would — the
compositor (Wayland or X11) sees a real input device.

Runs as root (`sudo -n python3 uinput.py`; /dev/uinput is root-only). Reads
one command per line on stdin and answers `ok` once the keys are sent:

  text <characters>   US-layout characters, Shift added for the upper row
  key <name>          enter / space / backspace / escape / tab / capslock / 0–9,
                      the arrows (up / down / left / right), home / end
  chord <mods>+<key>  modifiers (ctrl / alt / shift / super) held around one
                      key or character: `chord ctrl+alt+r`, `chord shift+enter`
  tap <seconds> <k>   wait, then type one character or named key, with no gap
                      after it — the soak driver's paced typing and timed presses
"""

from __future__ import annotations

import sys
import time

from evdev import UInput, ecodes

# The compositor needs a moment to adopt a new device before its first key.
DEVICE_SETTLE_S = 1.0
KEY_GAP_S = 0.04
NAMED_KEYS = {"enter": "ENTER", "space": "SPACE", "backspace": "BACKSPACE", "escape": "ESC", "tab": "TAB"}
MODIFIERS = {"ctrl": "LEFTCTRL", "alt": "LEFTALT", "shift": "LEFTSHIFT", "super": "LEFTMETA"}
PUNCTUATION = {
    "-": "MINUS", "=": "EQUAL", "[": "LEFTBRACE", "]": "RIGHTBRACE", ";": "SEMICOLON", "'": "APOSTROPHE",
    "`": "GRAVE", "\\": "BACKSLASH", ",": "COMMA", ".": "DOT", "/": "SLASH", " ": "SPACE",
}
SHIFTED = dict(zip('_+{}:"~|<>?!@#$%^&*()', "-=[];'`\\,./1234567890"))


def key_for(character: str) -> tuple[int, bool]:
    """(key code, needs Shift) for one US-layout character."""
    shift = character.isupper() or character in SHIFTED
    base = SHIFTED.get(character, character.lower())
    name = PUNCTUATION.get(base, base.upper())
    return getattr(ecodes, f"KEY_{name}"), shift


def named_key(name: str) -> int:
    return getattr(ecodes, f"KEY_{NAMED_KEYS.get(name, name.upper())}")


def tap(device: UInput, code: int, shift: bool = False, held: tuple[int, ...] = (), gap: float = KEY_GAP_S) -> None:
    modifiers = (*held, ecodes.KEY_LEFTSHIFT) if shift and ecodes.KEY_LEFTSHIFT not in held else held
    for modifier in modifiers:
        device.write(ecodes.EV_KEY, modifier, 1)
        device.syn()
    device.write(ecodes.EV_KEY, code, 1)
    device.syn()
    device.write(ecodes.EV_KEY, code, 0)
    device.syn()
    for modifier in reversed(modifiers):
        device.write(ecodes.EV_KEY, modifier, 0)
        device.syn()
    time.sleep(gap)


def chord(device: UInput, spec: str) -> None:
    *mods, key = spec.split("+")
    held = tuple(getattr(ecodes, f"KEY_{MODIFIERS[m]}") for m in mods)
    if len(key) == 1:
        code, shift = key_for(key)
        tap(device, code, shift, held)
    else:
        tap(device, named_key(key), held=held)


def main() -> int:
    with UInput(name="taigi-e2e-keyboard") as device:
        time.sleep(DEVICE_SETTLE_S)
        for line in sys.stdin:
            command, _, argument = line.rstrip("\n").partition(" ")
            if command == "text":
                for character in argument:
                    tap(device, *key_for(character))
            elif command == "key":
                tap(device, named_key(argument.lower()))
            elif command == "chord":
                chord(device, argument)
            elif command == "tap":
                wait, _, character = argument.partition(" ")
                time.sleep(float(wait))
                if len(character) > 1:
                    tap(device, named_key(character.lower()), gap=0)
                else:
                    tap(device, *key_for(character), gap=0)
            else:
                print(f"error unknown command {command!r}", flush=True)
                continue
            print("ok", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
