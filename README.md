# Computer Graphics

## Old version - made by human

![Human made product](light-seeking-spider/legacy-cpp/preview.gif)

Old bug XDD

![Old but gold](light-seeking-spider/legacy-cpp/old-but-gold.gif)

## Modern time

Two small 3D games written in Rust and OpenGL. All meshes, textures and sounds are generated in code.
Executed files are in target/release/.

| [Light Seeking Spider](light-seeking-spider/README.md) | [Paper Plane](paper-plane/README.md) |
| --- | --- |
| ![](light-seeking-spider/preview.jpg) | ![](paper-plane/preview.jpg) |
| Stealth: crawl over floor, walls and ceiling, drain the lamps, avoid the robots. | Racing: fly a folded sheet of paper through a giant study. |

## Running

Needs [Rust](https://rustup.rs) and a GPU with OpenGL 3.3.

```bash
cargo run --release -p light-seeking-spider
cargo run --release -p paper-plane
```

The games open no terminal of their own. After `cargo build --release` they can also be started with a
double click: `target/release/light-seeking-spider.exe` and `target/release/paper-plane.exe`.

Options go after `--`:

| Option | Effect |
| --- | --- |
| `--quality low` | For integrated graphics |
| `--size 1920x1080` | Window size |
| `--autoplay` | Let the computer play |
| `--screenshot out.png --after 10` | Save a picture of the game after 10 simulated seconds |

`cargo test --workspace` runs the tests, which include complete games played by the autopilots.

## Layout

```
crates/engine          window, renderer, HUD, audio, collision: everything both games share
light-seeking-spider   the spider game
  legacy-cpp           the original C++/FreeGLUT program
paper-plane            the plane game
```

## How the light works

- **Shadows**: every spot light has its own shadow map. Shadows are sharp where an object touches
  a surface and get softer with distance (percentage-closer soft shadows).
- **Light shafts**: the air is sampled along each view ray and tested against the same shadow maps,
  so objects cut dark shafts into the beams.
- **Finish**: HDR, GGX materials, ambient occlusion, bloom and ACES tone mapping.

Collision uses signed distance functions. Their gradient is what tells the spider which way is up.
