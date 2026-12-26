# Brightness popup: WhiteSur-style build spec (Win32)

## Size at 100% scaling

| Item | Value |
|---|---|
| Popup | 320 × 90 px |
| Padding | 16 px top, 18 px sides |
| Corner radius | 12 px (see Window corners) |
| Track | 6 px high, radius 3 px |
| Knob | 22 px circle |
| Slider hit area | 44 px high |
| Text | 14 px |

## Colors

| Item | Light | Dark |
|---|---|---|
| Background | `#F6F6F6` | `#2B2B2E` |
| Border | `#D0D0D4` | `#48484C` |
| Text | `#1D1D1F` | `#F5F5F7` |
| Secondary text and icons | `#5F5F63` | `#B4B4BA` |
| Track | `#D4D4D9` | `#55555A` |
| Fill | `#007AFF` | `#0A84FF` |
| Knob | `#FFFFFF` | `#FFFFFF` |

## How to draw it

| Part | Method |
|---|---|
| Track and fill | `RoundRect` |
| Knob | `Ellipse` |
| Knob shadow | Alpha-blended rings |
| Sun icons | `Ellipse` and lines |
| Smooth edges | Draw shapes at 4×, scale down, then draw text at normal size |
| Font | Segoe UI |

## Window corners

DWM rounded corners (Windows 11) use a fixed system radius, smaller than 12 px. For exactly 12 px, use a layered window with per-pixel alpha.
