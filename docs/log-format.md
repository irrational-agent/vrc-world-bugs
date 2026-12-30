# Lines in VRChat's log

The script in the world writes the visitor's position with a plain `Debug.Log`. VRChat adds these lines to the log
`%USERPROFILE%\AppData\LocalLow\VRChat\VRChat\output_log_<date>_<time>.txt`, and World Bugs reads them there.

Any world can write such lines. The program does not care which script made them, as long as the format is the same.

## General rules

- Every line begins with `[WorldBugs] ` and the version of the format, which is `1` now.
- Then comes the name of the line (`hello` or `pose`) and after it the fields as `name=value`, separated by one space.
- All numbers are whole. A fraction has a comma in Windows in some languages and a dot in others, so there are none.
- The program skips fields and lines that it does not know. A new field can be added without a new version. The version
  goes up when the meaning of existing fields changes. An older program then asks to be updated.

## The `hello` line

The script writes it once, when it starts.

```
[WorldBugs] 1 hello i=250 h=10000 vr=0 w=2026-12-30, evening
```

| Field | Meaning |
|---|---|
| `i` | the shortest time between `pose` lines, in milliseconds |
| `h` | the longest time between them while the visitor stands still, in milliseconds |
| `vr` | `1` if the visitor is in a headset, otherwise `0` |
| `w` | the version of the world. This field is always the last one and may contain spaces |

## The `pose` line

```
[WorldBugs] 1 pose t=1798635421930 p=-37106,1755,10429 r=0,22500,0 f=6000 s=1920x1080 b=-37035,5,10500
```

| Field | Meaning |
|---|---|
| `t` | the time in milliseconds since 1 January 1970, UTC |
| `p` | the position of the camera, that is, of the eyes: `x,y,z` in millimetres |
| `r` | the rotation of the camera: `pitch,yaw,roll` in hundredths of a degree |
| `f` | the vertical field of view in hundredths of a degree |
| `s` | the size of the picture in pixels |
| `b` | the position of the player's feet: `x,y,z` in millimetres |

While VRChat's camera is open, the line has five more fields. `cp`, `cr`, `cf` and `cs` mean the same as `p`, `r`, `f` and
`s`, but for that camera. `cm` is its mode, for example `PhotoOrVideo`.

```
… cp=1500,2250,-3125 cr=1250,27100,1500 cf=3330 cs=1920x1080 cm=PhotoOrVideo
```

Positions and angles are the same as in Unity: `transform.position` and `transform.eulerAngles`.

## When the script writes

It looks at the cameras every `i` milliseconds and writes a line if:

- the camera has moved by more than 1 cm;
- it has turned by more than 0.3°;
- the field of view has changed by more than 0.3°;
- VRChat's camera has been opened or closed;
- `h` milliseconds have passed since the last line.

A line takes about 150 bytes. A visitor who never stops moving adds about 2 MB per hour.

## How the program finds the place of a picture

The program knows the time of the picture to the millisecond. It takes the two lines around that time and works out the
place between them. If nothing changed after the last line, the visitor stood still, so the last place holds.

The place stays unknown if the script was silent for longer than `h` and a few more seconds. If the visitor moved by more
than 6 m between two lines, it was a teleport, and the program takes the line that is nearer in time instead of a point
in the middle.

For a photo taken with VRChat's camera the program uses `cp`, `cr` and `cf`. If they are missing, it uses the eyes and
says so in the report.
