# Light Seeking Spider

![](preview.jpg)

You are the spider. Four coloured lamps burn in the corners of a workshop. Drain them all, then escape through
the vent in the ceiling. Every lamp that goes out makes the room darker, and calls in another hunter.

## Controls

| Input | Action |
| --- | --- |
| W A S D | Crawl, on any surface |
| Mouse | Look |
| Shift | Sprint (hunters hear it) |
| Space | Jump where you look |
| Right click | Zip along a thread to the crosshair |
| Left click | Shoot a web |
| Esc | Pause |

## Tips

- The eye at the bottom shows how visible you are. Shadows hide you.
- Torch colours: blue is patrolling, amber is searching, red has found you.
- A webbed hunter is helpless for a few seconds. Touch it to destroy it.
- Flies restore health and silk. They like the lamps too.
- Draining a lamp is noisy.

## Code

| File | Contents |
| --- | --- |
| `game.rs` | Rules (`Hunt`) and screens, input, sound (`SpiderGame`) |
| `spider.rs`, `legs.rs` | Movement on surfaces; stepping and inverse kinematics |
| `bots.rs`, `nav.rs`, `combat.rs` | Hunters, path finding, projectiles |
| `room.rs`, `lamps.rs`, `prey.rs` | The workshop and what is in it |
| `camera.rs`, `render.rs`, `hud.rs` | What you see |
| `autopilot.rs` | Plays the title screen, `--autoplay` and the tests |

The original C++ program is in [legacy-cpp](legacy-cpp/README.md).
