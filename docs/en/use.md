# Using Cometa

[Documentation](README.md) · [Castellano](../uso.md) · [Install](install.md) · [Before you fly](first-session.md) · [Supported drones](../COMPATIBILITY.md)

Cometa flies the drone, shows its video and keeps your flights on your computer. It does not open a browser or need the Internet to fly. To try it without a drone, press **F9**.

## Open Cometa and connect a drone

With no drone, Cometa opens on **Connection**. At the bottom, under **Type of drone**, pick yours:

| Type of drone | What you need | What to do |
|---|---|---|
| **DJI Neo** | Bluetooth and Wi-Fi | Switch it on, put it on the ground and press **Connect** |
| **BETAFPV** | ELRS (ExpressLRS, a radio control system) radio over USB; video through an HDMI capture card | Choose the radio port and press **Connect** |
| **MAVLink** | ArduPilot or PX4, on MAVLink 2 | Type the address (`udpin:` or `udpout:`) or pick one, then connect |
| **Betaflight** | Flight controller over USB, props off | Read-only bench: [USB bench guide](bench.md) |
| **Simulator** | Nothing | Choose the simulated drone |

![Connection screen with a drawing of the drone, the Connect button and the row of drone types](../img/app/connect-en.webp)

- The screen ticks off each step and says what to do if something fails. The Neo may ask you to press its button.
- If Bluetooth fails on the Neo, open **Connect by hand** and type the network and password shown in the DJI app. There you also find **Connect over Wi-Fi**, **I am already on its network** and **Pair again**.
- An RC-N3 controller linked to the Neo hides it from Bluetooth and from its Wi-Fi: unlink or switch off the controller and restart the drone.
- With BETAFPV, **Try the controller without transmitting** shows what is read from the controller and sends nothing. Video opens separately, under **Video over HDMI**.
- Before using real hardware, check [what has been tested](../COMPATIBILITY.md).

## The cockpit

Cometa starts in **Safe mode**: you see the video but it commands nothing. Press that button, with the sticks centred, to get **Controls active**. In the simulator they are already active.

![Cockpit in flight: video filling the window, flight buttons on the left, camera buttons on the right and instruments below](../img/app/cockpit-en.webp)

| Where | What is there |
|---|---|
| Top left | **Menu**, link status and **Normal mode** or **Sport mode** |
| Top centre | Heading |
| Top right | **Picture only (F8)** and GPS, link and flight time. Press them for **Link status** |
| Left | **Safe mode** or **Controls active**, **Take off** or **Land**, **Return home**, **Land now** and, on the ground, **Controller** or **Keyboard** |
| Right | **Record**, **Photo**, **Vision** and the camera tilt |
| Bottom left | Minimap, wind, flight zone and the second camera if there is one (**V** swaps them) |
| Bottom | Sticks being sent, height, speed, distance and battery |

Buttons that do not apply to your link are not shown. If one is greyed out, it says why beside it or when you press it.

### Take off, return and land

- With a controller and a good GPS fix, **Take off** (**T**, or **Y** on the controller) takes off without asking. With the keyboard or without GPS it asks for confirmation: focus starts on **Cancel** and ← and → move between buttons. In the simulator, **T** takes off without asking with the keyboard too.
- With **Keyboard**, press **T**, press **T** again in the confirmation to check the keyboard, then confirm.
- Without GPS you must confirm every take-off. Without GPS there is no return to the home point (where the drone took off) and no distance limit.
- **Return home** (**Home** key, from the cockpit only) asks for confirmation. It needs active controls, a link and a home point.
- **Land** (**L**, or **B** on the controller) brings the drone down. **Land now** is a forced landing: hold the button, **F** or **View** for 1 s. If you let go or something else opens, start again. It has not been tested in real flight.

### With BETAFPV (ELRS)

There is no return home or height hold. Arming lets the motors spin; disarming stops them. Try it with the props off first: they may spin on arming. Details and risks in [Before you fly](first-session.md#elrs).

1. Press **Enable control** and confirm. It needs the controller, throttle all the way down, the other axes centred and telemetry.
2. Centre the sticks and press **Start climb**. Up raises the throttle, down lowers it, and the centre leaves it as it is.
3. To put the throttle at minimum, pull the stick all the way down. **Min throttle** (**L**) only works with the stick already down, everything else centred and no button pressed. Neither disarms. **LB + RB** for 0.3 s disarms, in flight too: the drone falls.

### Viewer and alerts

**F8** leaves the picture and the parts you choose in **Settings › Video**. **Land** (or **Min throttle**), **Disarm** and **Land now** stay within reach, and **Leave the viewer** takes you back.

![Viewer with the picture alone, heading, height, speed, distance, battery and minimap](../img/app/viewer-en.webp)

- Alerts show at the top centre: red is danger, amber is caution.
- If the video freezes, **K** asks for a full picture.
- With no camera but with GPS (MAVLink or ELRS), the map takes the place of the picture, follows the drone and draws its track. The **HDMI** button opens the video of a capture card, and with it come **Record**, **Photo** and **Vision**.
- With a drone, a capture card or the simulator running, the screen stays on.

**Esc** goes back one step: it closes a dialog, a menu or the viewer. On the ground with a link it opens the menu, in the simulator the pause and in flight it asks. It does not close Cometa. To quit use the window button, **Cmd+Q** or **Alt+F4**, or **Settings › System › Quit Cometa**. In full screen, pages (not the cockpit) also have a button at the top right. With an unsaved route, it asks before quitting.

## The sidebar

**Menu** (or **M**) opens it without dropping the link. At the bottom you keep a small picture, the battery and, in flight, **Land**.

| Page | Key | What it is for | Guide |
|---|---|---|---|
| **Connection** | **F1** | Connect or disconnect | this guide |
| **Maps** | **Shift+M** | **Explore**, **Download** for offline use, **Plan** routes, **Compare** and **Forest** | [Maps](../mapas.md) |
| **Flights** | **F4** | Your list of flights; each opens with video, map, graphs, events and photos on one clock | [Flight review](../flight-review.md) |
| **Vision** | **F2** | **Live** and **Models** | [Vision](../vision.md), [catalogue](../MODELOS.md) |
| **Autopilot** | **F10** | **Follow me**, **Watch**, **Search** and **Practise by hand** | [Autopilot](../autopilot.md) |
| **Assistant** | **F6** | Questions about your flight | [Voice](../VOZ.md) |
| **Settings** | **F7** | Everything else | below |

When there is a new version, **Update to …** shows at the foot of the sidebar. It does not show with a drone or the simulator running.

![List of flights with date, height, duration and distance](../img/app/flights-en.webp)

### Flights

**Open CSV…** opens a log from elsewhere; try [oaks.csv](../examples/oaks.csv?raw=true). Inside a flight, **Export the flight** creates the PDF report and GeoJSON, a JSON summary or SRT subtitles.

### Vision

Detection is off at first, runs on your computer and can be wrong. It does not move the drone. Download the models you want under **Models**, then switch it on under **Live**. **Mark sighting** saves the frame.

### Autopilot

These are rehearsals in the simulator: with a drone connected, you keep control.

![Autopilot with Follow me selected and its path on the map](../img/app/autopilot-en.webp)

### Assistant

Cometa itself answers about weather, airspace, traffic and your flights, sending nothing. With **Add AI** you choose OpenAI, Anthropic, Ollama (on your computer), QDivZero or NaN builders, and see what data goes out; the AI replies in the language of your question. It cannot act on the flight. To ask by voice, hold **F12**.

## Settings

**Find a setting** finds any of them. What you change in the simulator lasts until you leave it, except the language.

![Flight settings with the stick response curve](../img/app/settings-en.webp)

### Flight

| Setting | Default | Range |
|---|---|---|
| **Top speed** | 60 % | 10 to 100 % |
| **Smoothness at the centre** | 20 % | 0 to 60 % |
| **Dead zone** | 8 % | 3 to 25 % |
| **Stick mode** | **Mode 2** (throttle on the left) | **Mode 1** or **Mode 2** |
| Reverse throttle, yaw, forward and back, sideways | off | |

With MAVLink, speed and smoothness are not shown: the autopilot decides them. With ELRS and MAVLink, the mode and reversed axes apply when controls are enabled again.

**Profiles** keep speed, smoothness, dead zone and safety limits. You can have 8 of your own.

| Profile | Speed / smoothness / dead zone | Lands at | Geofence (high and away) | **Descend if it leaves** |
|---|---|---|---|---|
| **First flight** | 35 % / 20 % / 12 % | 20 % | 30 m and 30 m | yes |
| **Wildlife** (turns Vision on) | 50 % / 30 % / 10 % | 20 % | 60 m and 60 m | yes |
| **Forest** | 50 % / 30 % / 10 % | 25 % | 100 m and 100 m | no |

### Controller

See [Controller](#controller-1).

### Safety

| Setting | Default | Range |
|---|---|---|
| **Satellites needed** | 12 | 0 to 20 |
| **Steady GPS before take-off** | 10 s | 0 to 120 s |
| **Max height** | 60 m | 10 to 120 m |
| **Maximum distance** | 60 m | 10 to 200 m |
| **Descend if it leaves** | off | |
| **Land on reaching** (battery) | 12 % | 5 to 40 % |
| **Flight and warning sounds** | on | |
| **Volume** | 70 % | 0 to 100 % |

If the drone leaves the geofence, the cockpit says so and a warning sounds. With **Descend if it leaves**, it comes down once it goes 20 % past the limit. Distance needs GPS and a home point; height does not. With ELRS none of this acts: no geofence, no battery landing, no GPS wait. With MAVLink at most 6 satellites are asked for, and the autopilot checks the rest. Permission to fly without GPS is never saved. Under **Batteries** you list yours and count their cycles.

In **Batteries**, **Pre-fill with LAVA II 1S · 680 mAh** suggests an unused name and selects LiHV. Check the details before adding the pack. Use **Log charge** to record how you left each battery. The reminder counts 48 hours from when you marked it full. Cometa does not measure resting charge or operate the charger.

The minimum recorded in flight can vary with motor load and is shown separately. Adding a cycle clears the earlier charge entry. In the simulator the log is read-only and the cockpit voltage is simulated.

### Airspace

| Block | Default | What it does |
|---|---|---|
| **ENAIRE flight zones** | all three kinds shown, once downloaded | Spain only: [ENAIRE guide](../ENAIRE.md). Not a flight authorisation |
| **Your position** | **From the internet connection** on | Sends your IP to ipwho.is or ipapi.co. It only tells which town you are in: it centers the map and serves the weather, but measures no distances. For that you need a USB GNSS receiver or, on Windows, its location |
| **Check the weather** | off | Sends your position, rounded to 1 km, to Open-Meteo. Shows the wind at 10, 80 and 120 m |
| **No take-off in too much wind** | off | DJI Neo only, with recent data of 8 m/s or more. Warns from 5 m/s, or gusts of 6 |
| **Show other aircraft** | off | [ADS-B guide](../ADSB.md) |

Wind is guidance, not permission to fly. Data: *Weather data by Open-Meteo.com*, free for non-commercial use only. For commercial use, put your key in `weather.key`, in the settings folder.

### Video

In the drawing of the viewer, touch a part to remove it or put it back.

| Setting | Default |
|---|---|
| **Data over the video** (**H**) | on |
| **Video on the whole screen** | off |
| **Fast drawing** | off |
| **Record a pair** (one clean MP4 and one with data) | off; with HDMI it always does |

**More options** holds **Log network traffic** (off) and **Telemetry as CSV**; neither works with ELRS or MAVLink.

### Simulator

On Windows the built-in controller on the original Legion Go (17EF:61EB) uses XInput on the start screen and in the simulator. Connect just that controller with its standard layout and release the sticks, triggers and buttons when returning to the window. Press **F5** at the start screen to test it. Custom mappings and aircraft connections continue to use the previous input path.

Choose a drone, location, wind and propeller sound. With the Meteor you can adjust the camera tilt (0 to 50°), field of view (95 to 130°) and ANGLE response. You can also change the quality and open a background video. See [The simulator](#the-simulator).

### Web panel and cloud

Both are off. The web panel is read-only, on port 8090: [Web panel](../PANEL-WEB.md). The cloud copy sends nothing until you link the computer, and **Live card** has its own switch, off: [Cometapp Cloud](../COMETAPP-CLOUD.md).

### Streaming

Sends the video to a program on this same computer, such as OBS, never in flight. You can rehearse in the simulator: [Streaming](../EMISION.md). Key **Shift+E**.

### System

**Power mode** decides how hard vision and the simulator work:

| Mode | Pictures vision looks at | Simulator on a 144 Hz screen |
|---|---|---|
| **Saver** | 4 a second: it warns up to half a second later | About 50 a second |
| **Balanced** (default) | 12 a second, or 4 when it counts crowns | About 70 a second |
| **Maximum** | 12 a second | Up to 144 a second |

The drone video and the controls are the same in all three.

Also here: updates (**Check when Cometa opens** is on, and GitHub sees your IP), language, **Interface size** (100 to 200 %, up to what fits the window), **Reduce motion**, release notes, licences, this manual and **Cometa data**. The language follows your system, or English if Cometa does not have it. To update, see [Install](install.md) or, on a Mac, [macOS](../macos.md).

### Keys and Log

**Keys** repeats the table below. **Log** (**F3**) shows what Cometa is doing and, under **Controls and alerts**, who was in control and what sounded. **Send diagnostics** lets you read it before opening a GitHub issue, which you submit: [Log](../LOGS.md).

## Keys

On some Macs you have to hold **fn** with the F keys.

| Key | What it does |
|---|---|
| **T** | Take off |
| **L** | Land (with ELRS, throttle to minimum) |
| **F** (hold 1 s) | Land now |
| **Home** (on a Mac without it, **fn+←**) | Return home, from the cockpit only |
| **W S A D** / **↑ ↓ ← →** | Left and right stick, if you fly with the keyboard |
| **Q** / **E** | Camera down and up |
| **Tab** | Sport mode |
| **R** / **P** | Record or stop / Photo |
| **K** | Ask for a full video picture |
| **H** | Hide or show the data over the video: the horizon, the minimap and the parts of the viewer |
| **V** | Swap the large and small video |
| F8 | Viewer / Cockpit |
| **F11** | Full screen (Windows starts that way) |
| **F12** (hold) | Talk to the assistant |
| **M** | Open or close the menu |
| **Esc** | Close what is open |
| **F1** to **F7**, **F10** | Connection, Vision, Log, Flights, Controller, Assistant, Settings, Autopilot. In the simulator, during or after a manoeuvre, **F4** opens its review |
| **Shift+M** / **Shift+E** | Maps / Streaming |
| **F9** | Enter or leave the simulator (demo mode) |
| **C** | Switch between the onboard and ground views in free flight with WebGL |
| **Space** | In the simulator, pause or resume the background video |
| **1** / **2** / **3** | In the simulator, forest, wildlife or fire in the background video |
| **Enter** | In the simulator, start the prepared practice or, after a crash, return to the H |

With a confirmation open, flight keys and page keys do nothing.

## Controller

| Control | What it does |
|---|---|
| Sticks | In mode 2: left, throttle and yaw; right, forward and back and sideways |
| **Y** | Take off |
| **B** | In the cockpit, land. In menus, pause and questions, go back |
| **A** | Photo in the cockpit; in menus, select |
| **X** | Record or stop |
| **View** (hold 1 s) | Land now |
| **Menu** | Sport mode |
| **LB** / **RB** (also the triggers or stick clicks) | Camera down and up |
| D-pad | Move the focus on screen. In the simulator, ↑ in the cockpit opens the pause |

**Y**, **B** to land, **View**, **Menu** and the camera only act with the DJI Neo and the simulator; **A** and **X** with all of them. With ELRS, **LB + RB** for 0.3 s disarms; with MAVLink, only the sticks fly it. With a page open, the flight buttons do nothing.

![Controller settings with the drawing and what each control does](../img/app/pad-en.webp)

Under **Settings › Controller** (**F5**):

- **Controller or keyboard**: which one you fly with. Change it on the ground, in Safe mode.
- **Check**: each control lights up when seen. To leave, press **B** twice.
- **Which controller**: choose one if there are several.

If the controller disconnects, Cometa warns you; with ELRS it also disarms without asking and, in flight, the drone falls. On Windows, Steam or Legion Space can take the controller over: close them.

### Other controllers and radios

For a controller Cometa does not recognise, or an EdgeTX or Radiomaster radio in USB joystick mode, press **Teach it my controller**. Move the sticks to their ends, do what it asks (**Skip** what yours does not have), try it and press **Save mapping**. Not possible with a drone connected.

If your radio's throttle has no spring, Cometa does not know where it is until you move it.

## Record and take photos

- **Record** (**R** or **X**) saves the original video as `.hevc` and, when you stop, turns it into `.mp4` without re-encoding. If you stop with the motors running, the MP4 is made on landing or on closing.
- **Photo** (**P** or **A**) saves a PNG.
- With an HDMI capture card two MP4s are recorded, clean and with data: [details](../field-preview.md).
- The simulator saves no photos or videos.

## The simulator

**F9** starts free flight immediately. Press it again to leave. You can also use `--demo` or choose a drone and location in **Connection › Simulator**. Disconnect the drone and capture card first. The simulator works offline and generates its own cockpit readings. Leaving restores your settings.

In **El Encinar** the Neo starts three metres above the H. Follow the tracks and ease off before the oak to judge the braking distance. Press **Esc** or up on the D-pad to pause. You can start on the ground on the same H, switch off the wind or mute **Propellers and air**. After pausing or changing controllers, release the keys and centre the sticks. If the active controller disconnects, choose **Continue** to resume.

In the **Workshop**, fly through the doorway and try passing under the workbench. With **Meteor75, manual throttle**, press **T** or **Y** to start the motors, then add power gradually. Releasing the stick holds the throttle setting. **Angle** helps the drone level itself and **Acro** holds its attitude. On the keyboard, in those two modes, a tap nudges the drone and holding the key takes the stick to its end. Automatic return is unavailable on the Meteor and in the workshop.

Each drone shows its own camera. The Neo's is stabilised and keeps straight lines straight. The Meteor's is a fixed fisheye: the horizon bends towards the edges, the picture smears in fast turns and the sun veils it when it hits the lens.

Brushing the leaves slows the drone down. From about 250 m from the H some trees are only scenery and you fly through them. On Windows the gamepad vibrates with every knock. If one stops the motors, **Enter**, **A** on the gamepad or **Return to clearing** (**Return to the H** in the Workshop) takes you back to the H with the battery you had left. The Meteor only warns about a low battery and the geofence: coming down is up to you until 3% is left.

Use **C** or **From the ground** in the pause menu to see how steering changes when the drone faces you. This view requires free flight with WebGL. Challenges, guided exercises and video analysis use the onboard camera. **F8** clears the view. Select the frame rate to see the rendering measurements.

Open **Challenges** from the pause menu or the drone selection screen. Orbit the oak, follow the walker or land on the H in a crosswind. Each attempt starts when you first move the controls. **In frame** is the share of the course with the subject framed, at the distance and height asked for and without touching anything. **Review** shows your path. **Practise this section** lets you repeat part of your flight without changing your session record, which is kept until you close Cometa. More exercises in [Learn without a drone](../field-preview.md).

## Where your data is kept

Flights (videos, photos, CSV, reports, sightings, positions and missions) go to the flights folder, chosen at startup in this order:

1. `flights_dir_override` in `settings.json`.
2. The `COMETA_FLIGHTS` variable.
3. A removable card or drive, in its `cometa` folder.
4. `Documents\cometa-rs` on Windows and `~/.cometa-rs` on a Mac.

Settings, credentials, profiles, controller mappings (`mandos.json`) and logs are in `%LOCALAPPDATA%\cometa-rs` (Windows) or `~/.cometa-rs`. Models are in `models` next to `cometa.exe` or in `~/.cometa-rs/models`; `COMETA_MODELS_DIR` changes the folder.

While it knows the drone's position, Cometa saves it to `ultima-posicion.json` and `posiciones-AAAA-MM-DD.csv`, useful for finding it. When a Neo session stops it also writes an `informe-*.md` report. **Settings › System › Open the folder** takes you to your data.
