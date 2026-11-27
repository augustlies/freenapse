#!/usr/bin/env python3
"""Check text and control contrast against the actual GDI theme tokens."""
from pathlib import Path
import re

source = (Path(__file__).resolve().parents[1] / "src/ui/draw.rs").read_text()
tokens = {
    name: tuple(int(n, 16) for n in channels)
    for name, *channels in re.findall(
        r"pub const (\w+): u32 = rgb\(0x([\da-f]+), 0x([\da-f]+), 0x([\da-f]+)\)", source
    )
}

def luminance(rgb):
    def linear(n):
        n /= 255
        return n / 12.92 if n <= 0.04045 else ((n + 0.055) / 1.055) ** 2.4
    return sum(linear(n) * k for n, k in zip(rgb, (0.2126, 0.7152, 0.0722)))

def ratio(fg, bg):
    a, b = sorted((luminance(tokens[fg]), luminance(tokens[bg])))
    return (b + 0.05) / (a + 0.05)

checks = [(fg, bg, 4.5) for fg in ("TEXT", "MUTED", "DIM", "ACCENT_TEXT", "WARN", "ERR", "BLUE") for bg in ("BG", "PANEL", "CARD")]
checks += [("ON_ACCENT", bg, 4.5) for bg in ("ACCENT", "ACCENT_HI", "ACCENT_DK")]
checks += [("TRACK", bg, 3) for bg in ("BG", "PANEL", "CARD")]
failed = [(fg, bg, ratio(fg, bg), minimum) for fg, bg, minimum in checks if ratio(fg, bg) < minimum]
for fg, bg, value, minimum in failed:
    print(f"FAIL {fg}/{bg}: {value:.2f}:1, expected {minimum}:1")
assert not failed, "Theme contrast failed"
print(f"PASS: {len(checks)} contrast pairs; minimum body text 4.5:1, control boundaries 3:1")
