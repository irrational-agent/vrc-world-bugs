# World Bugs

*[Українською](README.uk.md)*

A Windows program for people who walk around VRChat worlds and notice bugs. You press a key, and the program saves a
picture of what you see. You add a few words, and the program itself records where you stood and where you looked. With
these numbers the author of the world finds the same spot and sees the bug from the same side.

![The window of the program](docs/window-en.png)

The location comes from the world: a small script in it writes your position into the game's log on your PC, and the
program reads it there. The script is part of this project and can be [added to any
world](#adding-the-script-to-your-world). The first world that has it is [Kyiv - Andriivskyi
Descent](https://vrchat.com/home/world/wrld_7af96a75-3bf8-4a5a-b30b-e1440121cf1c). In other worlds the program still
saves pictures and comments, only without the location.

## Installing

Download `world-bugs.exe` from [Releases](https://github.com/irrational-agent/vrc-world-bugs/releases/latest) and start
it. It is a single file that needs no installation and no VRChat login.

The file has no digital signature, so Windows may show "Windows protected your PC" at the first start. Click **More
info** and then **Run anyway**.

The program speaks English and Ukrainian. At first it follows the language of Windows, and you can choose another one in
the settings.

## Reporting a bug

1. Open World Bugs and VRChat.
2. Stand where the bug can be seen and press F9.
3. A small window appears over the game. Write what is wrong and press Enter. The keyboard goes back to the game.

![The comment window over the game](docs/note-en.png)

If you do not need a comment yet, press Esc. The picture stays in the list, and you can write the text later.

In a headset it is easier to take a photo with VRChat's camera. A photo taken in a world that collects bugs appears in
the list by itself. It shows what the camera saw, so the recorded location is that of the camera and not of your eyes.
If you took it while the program was closed, the program offers to add it the next time it starts.

You can also add a picture with the plus button or drag it onto the list on the left.

## Writing a suggestion

If you want to suggest something or say what you do not like, you need no picture. Click the button with a message above
the list and write. You can add your own pictures too, if they help.

If the author of the world takes messages from everybody, you can also write without the program, from a phone for
example, at [bugs.irrational-agent.dev](https://bugs.irrational-agent.dev).

## What you can do with a report

- **Mark the spot on the picture.** Click where the bug is. Click the mark again to remove it.
- **Add references**, that is, photos that show how it should look. Click **Add**, drag files onto the report or paste a
  picture with Ctrl+V.
- **Mark the bug as fixed.** The report moves to the closed ones but does not disappear.
- **Delete the report.** Its folder goes to the Recycle Bin.

## Sending the reports to the author of the world

Some worlds collect reports on a server. For such a world the program can send your reports by itself, but only after
you agree to it in the settings. It sends a report when it has a comment, a few seconds after you have finished writing,
and sends your later changes too. If there is no internet, it tries again later.

The author can fix the bug or decline it, and can write you an answer. The program shows a message about it, and the
answer appears under your comment. You do not need an account for that. When the author makes a public issue on GitHub
from your report, a link to it appears there too. The issue describes the bug in other words, without your text and
pictures.

The server receives the text, the pictures, the location and the time. It does not receive your name. When you delete a
report in the program, it disappears from the server too. A report that is fixed or declined is deleted from the server
half a year later. Claude, an AI model, may help the author to read the reports and to answer them. The author decides
whether everybody can send reports or only people who got a key.

Kyiv - Andriivskyi Descent is the only world that uses this server now. If you make your own worlds, you can run
[the same server](server/README.md) for them.

### Exporting into a file

The **Export** button puts the reports into one ZIP file. It takes the reports that the list shows now. To choose only
some of them, point at a report and tick the box on its picture.

The archive has:

- `reports.md` for reading: comments, locations and pictures;
- `reports.json` with the same data for programs;
- folders `0001`, `0002` and so on with the pictures and references.

The position of the camera is six numbers, `x y z yaw pitch fov`. They are Unity world coordinates: metres for
distances, degrees for angles, and a vertical `fov`. When `yaw` is 0, the camera looks along the Z axis, and when it is
90, along the X axis. A positive `pitch` means looking down. In Unity the rotation of the camera is
`Quaternion.Euler(pitch, yaw, 0)`.

## Why the location may be unknown

VRChat does not tell other programs where you stand. Only the world itself can do that. The dot in the lower left corner
shows whether the location is being recorded now:

- green: the world shares the location;
- orange: the world does not share it;
- grey: the game is not running, or you are not in a world yet.

In VR the field of view of the headset differs from that of the game's window on the monitor. So for a picture taken
with the key it is approximate, and the program reminds you of it.

## What the program reads and keeps

Reports are kept in the folder `.world-bugs` in your Windows user folder. Until you agree to send them to the author of
the world, they do not leave your PC.

VRChat's log and its photos contain the names of people who were nearby. From the log the program takes only the name of
the world, the path to the photo and the lines of the world's script, and it removes all hidden data from its copies of
the pictures. Still, other players and the names above them may be visible in the picture itself. Look through the
pictures before you write a comment that lets them go, or before you give the file to anyone.

## Settings

The gear button opens the settings. There you can choose another key, turn off the comment window over the game, choose
from which worlds photos are taken, agree to send reports or stop it, and change the language. The key works only while
VRChat's window is active, so it does its usual job in other programs.

## Adding the script to your world

1. Copy [`world/WorldBugsPose.cs`](world/WorldBugsPose.cs) into the `Assets` folder of the world's project. Unity has to
   create an UdonSharp Program Asset for it.
2. Add an empty object to the scene and put `WorldBugsPose` on it.
3. Before every upload write a date or a version number into the field **World Version**. It goes into every report.
4. Say in the description of the world that it writes the player's position into the log on their PC.

The script sends nothing over the network. Four times a second it checks whether the view has changed, and only then
writes a line of about 150 characters. An hour of constant movement adds about 2 MB to the log. On Android and iOS the
script does nothing, because the program cannot read the log from there.

The format of the lines is described in [docs/log-format.md](docs/log-format.md).

## For developers

You need [Rust](https://rustup.rs). This installs the program from the code and adds it to the Start menu:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\install.ps1
```

`cargo test` checks the program without the game. The window tests leave pictures in `target/ui`.

To try the key without VRChat, start a stand-in for the game:

```powershell
cargo build --bins --examples
$env:WORLD_BUGS_LOGS = "$env:TEMP\world-bugs-try\logs"
$env:WORLD_BUGS_HOME = "$env:TEMP\world-bugs-try\home"
$env:WORLD_BUGS_GAME = "fake_game.exe"
Start-Process target\debug\examples\fake_game.exe
Start-Process target\debug\world-bugs.exe
```

In its window F9 takes a picture, and P stands for the button of VRChat's camera.

---

World Bugs is not affiliated with VRChat Inc.
