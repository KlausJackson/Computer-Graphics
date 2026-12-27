# Paper Plane

![](preview.jpg)

A three-lap race between three paper planes: over the desk, under the books, around the ceiling fan.

## Controls

| Input | Action |
| --- | --- |
| A D or ← → | Bank left and right |
| W S or ↑ ↓ | Climb and dive (`I` inverts) |
| Shift | Brake, for tight turns |
| Space | Boost |
| R | Back to the last gate |
| Esc | Pause |

## Tips

- Diving gains speed, climbing costs it. Too slow and the plane stalls.
- Golden stars refill the boost; every gate gives a small push.
- The heaters blow warm air upwards: free height.
- Flying right behind a rival puts you in the slipstream.
- Glancing off a wall costs speed. Hitting it head-on crumples the plane.

## Code

| File | Contents |
| --- | --- |
| `game.rs` | Screens, input, sound |
| `race.rs` | Gates, stars, crashes, ranking |
| `flight.rs`, `pilot.rs` | Flight model and computer pilots |
| `course.rs`, `room.rs` | The track, and the study around it |
| `camera.rs`, `render.rs`, `hud.rs` | What you see |
