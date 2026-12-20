# Thornvale art guide

Every picture in the game is drawn in code, pixel by pixel, at the size it is
shown. This page is the rulebook; the tests in `src/art/mod.rs`,
`src/palette.rs` and `src/canvas.rs` check most of it.

## Style sentence

> Chunky 16-bit pixel art in the ENDESGA 32 palette, lit from the top left,
> with hard-edged bands of 3 to 5 shades per material, shadows leaning
> green-teal and highlights leaning yellow, a one-pixel near-black outline, no
> anti-aliasing, no transparency and no text.

The reference image is [`art/lineup.png`](art/lineup.png) (the cast at game
size; [`art/lineup-3x.png`](art/lineup-3x.png) is the same enlarged 3×). The
light direction is `canvas::LIGHT`, shared by every sprite and tile.

## Screen

- The game is drawn at **640×360** and enlarged by a whole number (2×, 3×, …)
  to fill the display. Extra room shows more of the world; nothing is ever
  stretched or scaled by a fraction.
- Ground tiles are **32×32** (a 32×16 diamond over a 16-pixel earth face); a
  map cell is 2×2 of them. The hero is about **48 pixels** tall: people and
  creatures are drawn at 75% of their measurements (`humans::SIZE`), each
  frame still drawn fresh, with outlines and eyes kept one or two pixels.
- All text uses the one built-in pixel font, drawn at whole-number sizes.
  Pictures never contain text.
- The camera eases after the hero but the hero always lands on whole pixels;
  sub-pixel camera motion is shown by shifting the finished picture by whole
  window pixels, so nothing shimmers.
- The world steps at a fixed 240 Hz, so 60 Hz and 120 Hz screens play alike.

## Palette

[ENDESGA 32](https://lospec.com/palette-list/endesga-32) from Lospec, 32
colours for everything: world, interface and effects. `src/palette.rs` names
them and groups them into ramps of 4 to 6 colours per material, dark to
light, where darks lean green-teal and lights lean yellow rather than one hue
darkened and lightened. Hit flashes, fades and tints are palette swaps.

## Light

- The world is drawn as palette indices, then a light map is drawn: ambient
  level plus rings of light around torches, the boss's heart, the exit and,
  underground, the hero's lantern.
- Light falls off in a few hard rings. Each light level maps every colour to
  another palette colour (`palette::light_table`), so the final picture only
  ever holds the 32 palette colours.
- Underground, walls stop light. Each light works out which floor cells it
  can see from its own cell; its rings are kept only on those cells, on the
  wall faces turned to them (outer walls count when the light reaches them
  from inside) and on what stands in lit cells.
- Underground the hero carries a torch in the free hand: its own frames
  for every facing, walk, swing and hurt pose, with a four-frame flame
  drawn at the torch top. It is the hero's light in the dungeon and is
  stopped by walls like any other.
- Torches can be snuffed and relit (walk up and press the action button);
  the warden blows out the torches near it when it is badly hurt, and the
  room goes dark.

## Animation

- Every frame is drawn from its own pose; nothing is rotated, scaled or
  stretched in code.
- Walks have 8 frames; key poses hold longer (the end of the sword swing is
  held about twice as long as the sweep).
- Hits flash solid white. Idle characters breathe and blink; trees, flowers
  and water sway and ripple.
- Sparks and particles are small squares that move whole pixels and step down
  their colour ramp as they die; nothing fades with transparency.

## Bringing in outside pictures

Any picture made elsewhere (a painting, a generated image) goes through
`pixelize::pixelize` before it enters the game: it is snapped to a grid with
one colour per cell, reduced to the palette, and given hard edges with no
see-through pixels. `pixelize::check` rejects anything with partly
transparent or off-palette pixels.

## Seeing the art

```sh
cargo run --example art_sheet -- art 3
```

writes `art/lineup.png`, `art/lineup-3x.png`, `art/atlas.png` (every frame
the game uses), `art/frames-3x.png` (each animation's frames in a row) and
`art/torch-3x.png` (the hero carrying a torch).
