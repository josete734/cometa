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
| **Betaflight** | Flight controller over USB, props off | The [USB bench](bench.md) checks the level on connection. Accelerometer calibration requires a supported board and two confirmations. |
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

**Before arming in ANGLE on the original Legion Go**, keep the aircraft still and level. With the standard XInput reader on Windows, Cometa checks each new arm request when the flight controller reports disarmed ANGLE (`STAB*` or `ANGL*`). Cometa uses its own conservative limits.

- At least 8 attitude observations spanning at least 2 seconds, with no gaps longer than 400 ms. Frames received at the same instant count as one observation.
- Roll and pitch must each be less than 1° from level. The difference between the highest and lowest readings on each axis must be 0.5° or less.

If the tilt reaches 1° or more, check the supporting surface and verify the level on the [USB bench](bench.md). Cometa does not automatically retry a refused request or cut active control based on this check. A stable reading cannot confirm that the motors lie in a horizontal plane. ANGLE does not hold position. **Progressive response in ANGLE** changes the stick curve and can increase the response near the end of travel. It does not enable self-levelling.

1. Press **Enable control** and confirm. It needs the controller, throttle all the way down, the other axes centred and telemetry. If the board says over the radio that it will not arm (Betaflight 2025.12 or later), the button explains it. If sounds are off, the dialog reminds you.
2. Centre the sticks and press **Start climb**. Up raises the throttle, down lowers it, and the centre leaves it as it is.
3. On the original Legion Go with the standard XInput reader, full down keeps lowering throttle progressively. Holding it there until zero locks the throttle. Other readers still cut immediately at full down. **Min throttle** (**L**) only works with the stick already down, everything else centred and no button pressed. Neither disarms. **LB + RB** for 0.3 s disarms, in flight too: the drone falls.

**Offline check.** With the radio unplugged and no session open, go to **Settings › Controller › Check**. On the original Legion Go, if the controller does not centre you will see the largest axis offset or a held button warning. All sticks and triggers must be below 6% in absolute value. The check never adjusts the centre or deadzone.

After reaching minimum throttle and releasing the sticks, practise holding **LB + RB** for 0.3 s on that screen. This checks only the gesture. It sends no commands and does not verify the link. Use free practice to rehearse throttle. **Disarm** is also available in the viewer and menu while control is active. If telemetry is lost while awaiting confirmation, the aircraft's state remains unconfirmed.

**Soft throttle** defaults on with the original Legion Go XInput reader. Since rc.13 both directions use the same rate. Halfway through usable travel, throttle changes by 6.25 percentage points per second. At full stick the rate is 20. Releasing holds throttle. **Altitude is manual.** Momentum can carry the aircraft down after power returns. Rehearse first in free Meteor practice with the same option enabled. Workshop scoring keeps the original response.

**Full downward travel now takes longer.** Going from 30% to zero normally takes 1.5 s. With soft throttle off it takes about 0.86 s (35 points per second down and 20 up). Change this in Connection while disarmed. Minimum throttle keeps its existing checks and does not disarm. If trapped on the ground, disarm with Safe or hold LB + RB for 0.3 s with the standard mapping. Disarming in flight causes a fall. Disconnect the battery before inspecting props, guards and motors.

**Meteor practice.** Since rc.15 the ELRS simulator profile and the map Meteor convert stick travel to CRSF and apply a 1050 receiver minimum and the Betaflight 4.5.3 throttle table with mid 45 and expo 50. The simulated stick position needed to hover can change. The workshop retains its previous response. Actual height also depends on the battery, props and motion. Blackbox instrument replay retains processed throttle.

**Air unit disconnected.** Cometa warns and hides the temperature when both English P1 disconnection labels appear in two consecutive readings at 1920 × 1080. The last scene can remain visible. Detection depends on label language, size and position. It cannot confirm live video and has no effect on control.

Nearly identical HDMI pictures for two seconds trigger an advisory in the ELRS cockpit and when requesting control. A stationary camera can also trigger it. A changing picture does not guarantee a usable link. Check that the view tracks actual movement while disarmed before flying. This advisory sends no commands.

Maximum roll and pitch percentages compare the two curves with your current gain and expo. They describe the signal sent. The actual tilt depends on the controller. Both preserve centre and neither compensates for drift.

#### Level and roll alerts

Select **Show level** on the bottom strip of the cockpit. The dot moves right when the drone’s right side dips and up when its nose rises. The flight controller supplies roll and pitch in degrees. If the last reading is more than 400 ms old, the dot disappears and dashes replace the figures. A level drone can still drift.

**Hide level** only closes the panel. Automatic alerts remain available, including in the **F8** viewer. They require a live link, confirmed arming in ANGLE and throttle above minimum. Link, battery and controller warnings take priority. These alerts never adjust the controls or brake the aircraft.

- **Controls centred** refers to the roll, pitch and yaw commands Cometa writes to the radio. After 500 ms with all three axes centred, Cometa looks for at least three attitude readings spanning 350 ms or more, with no gaps longer than 400 ms. If roll or pitch stays at least 2° from level in the same direction, the alert tells you which way the drone is leaning. When both stay less than 1° from level, the panel reads **Within 1°**. Between these thresholds it keeps measuring. Moving any of the three axes restarts the check.
- **Brief left roll input** or **Brief right roll input** means that after 500 ms at centre, the roll command moved at least 300 CRSF channel units in one direction and returned to centre within 250 ms. The alert gives the duration in milliseconds and stays visible for up to 2 s. This may be a deliberate correction. If you did not expect that input, check the [controller](#controller) with the radio disconnected.

With a live link and confirmed arming, **Min throttle · Drone armed** means Cometa sent the minimum command and the board still reports armed. A rounded 0% alone cannot trigger the warning. A roll or pitch of at least 30° reported within the last 400 ms highlights the tilt. The warning cannot measure motor speed, detect landing or disarm the aircraft. If it disappears, check the arming state.

#### Battery, current and temperature

With ELRS, the bottom strip shows the voltage and current sent by the flight controller, the mAh used since you plugged in the pack, the time left and the percentage. Dashes replace them when they stop arriving for 3 s. At the top right, **Armed** counts the time since the board confirmed arming: Betaflight does not say when it takes off.

- **Battery.** This is the percentage sent by the board. If `bat_capacity` is 0 in Betaflight, it comes from the voltage and drops under throttle. With **≈** it is an estimate: Cometa subtracts the mAh used from the capacity of the pack. To get it, choose a 1S pack in **Settings › Safety › Batteries** and mark it **Full** once charged. The mark lasts 48 h. On arming, the pack must read 4.0 V or more and have used no more than 20%.
- **Time left** runs down to a 20% reserve at the rate of the last few seconds. It appears after 8 s of flight, moves in steps of 10 s and hides at minimum throttle. Treat it as a guide: it changes with the way you fly.
- The estimate survives disarming and arming again on the same pack. It ends if telemetry pauses for more than 2 s, the counter steps back or you change the charge noted, and hides at 3.5 V or less. The **Battery at ~%** warning always uses the board’s percentage.
- **Steep tilt · Armed** appears above minimum throttle in ANGLE when roll or pitch reaches 40° for at least 300 ms across three or more readings at most 250 ms apart. If 1S current also reaches 10 A over at least 300 ms and three or more readings at most 600 ms apart, the high current alarm sounds and inspection is required before rearming. Tilt alone cannot establish a rollover. Cometa never disarms automatically in response.
- **High current at minimum throttle** warns when a 1S pack delivers 8 A or more for 300 ms with the drone armed and the throttle at minimum. It has its own siren and, on Windows, the controller shakes five times in a row. With AIRMODE the board can keep correcting hard after landing. On the ground, disarm. In flight the drone would fall.
- **Check motors** replaces **Enable control** if that current reaches 10 A. Cometa refuses the next arm but never cuts the motors or changes the flight in progress. Disarm, unplug the pack and check the motors and propellers. Then plug it in and select the button: it needs the drone disarmed and drawing 2.5 A or less. The lock survives closing Cometa.
- **P1** is the **Air Unit Temp** that the P1 HD receiver prints on the picture. Cometa reads it from 16:9 HDMI video 1280 to 4096 pixels wide. It warns from 85 °C, Cometa’s own threshold and not a manufacturer’s limit. Still and without airflow the unit heats up quickly: unplug it and let it cool.

Both current warnings need a battery reading at least every 600 ms. Neither proves that a motor is damaged or that the drone is on the ground.

With control active, **Weak link** sounds when less than half of the packets reach the receiver. The drone still obeys, but it is close to its failsafe: bring it nearer.

#### Motion from video

With the Meteor75 Pro P1, connect the ELRS radio over USB and the P1 HD video receiver’s HDMI output to the capture card. Open **Connection › BETAFPV › Video over HDMI**. Seeing the picture does not confirm you have control. Capture delay can vary. Do not rely on the capture card picture to pilot the drone.

Cometa automatically tracks the background. In **Show level**, the dot still shows the board’s tilt. The **From video** line indicates whether the drone may be moving sideways. With a forward-facing camera, a background moving right could mean the drone is moving left. The line gives the drone’s possible direction. It cannot measure speed or distance.

Cometa needs centred controls, visual cues across the picture and roll, pitch and yaw readings no more than 220 ms old. With control active it first requires 500 ms of centred commands. It looks for the same direction for at least 400 ms. An input between pictures or an orientation change on an intermediate frame resets the observation. With ANGLE armed and throttle active, the alert can appear with the panel closed. Tilt and brief roll alerts take priority.

Video delay, a blank wall, a moving object or graphics added by the receiver can hide motion or trigger a false alert. The drone can drift without triggering an alert. **On a real aircraft, Cometa never steers or brakes in response to video.**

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
| **Autopilot** | **F10** | **Follow me**, **Watch**, **Search**, **Orbit** and **Practise by hand** | [Autopilot](../autopilot.md) |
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

On Windows the built-in controller on the original Legion Go (17EF:61EB) uses XInput on the start screen, in the simulator, during video capture and for manual ELRS control. Connect just that controller with its standard layout and release the sticks, triggers and buttons when returning to the window. Custom mappings keep their existing input path.

The radio session waits for a centred reading with all buttons and triggers released. If input is lost, Cometa requests disarm and locks out the controller until you reconnect the radio on the ground. Disarming in flight stops the motors and the aircraft falls.

If the original Legion Go reports stick movement but XInput stays idle, choose **Open Legion Space** on the start screen or in Controller settings before connecting. Return to Cometa, release all controls and retest. This opens the installed Lenovo app on request. It cannot power on a controller. During a session the button is unavailable.

With the aircraft battery removed and the radio disconnected, open **Settings › Controller › Check** from the start screen (**F5** opens Controller). Look for **Offline ELRS controller check**. Release all controls, move only the indicated stick to the requested endpoint, then release it. This checks minimum throttle and return to centre on a separate instance of the ELRS reader. If the prompt is missing or input is interrupted, the check is incomplete.

To check for unwanted roll input, choose **Settings › Controller › Check › Test roll**.

1. Release all controls and leave both sticks still for 3 seconds.
2. In Mode 2, move only the left stick fully down (up if you inverted throttle). Hold until prompted to release. Mode 1 skips this step.
3. Move the right stick to the right. When prompted, release it and let it return on its own. Repeat to the left.

The test requires a 300 ms hold at each requested endpoint. It flags roll input outside the **configured dead zone** at rest or during the throttle check. It detects a bounce to the opposite side and a second excursion on the original side. Once the stick has returned at least halfway to centre, the check can detect a bounce even before the stick enters the dead zone. The peaks show the largest excursion in each direction during those checks.

Once travel falls below 80%, the stick has 350 ms to return to centre and must then stay there for 900 ms. Guiding the stick by hand can look like a slow return. A gap over 40 ms between polls interrupts the test. In either case release all controls and repeat. Checking the buttons and axes alone does not complete this test.

The test does not learn corrections or change the controller. Even a successful check cannot verify the transmitter, radio link, receiver or failsafe. It does not authorise arming or establish that the aircraft is safe to fly. See also [Controller](#controller-1).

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

If the drone leaves the geofence, the cockpit says so and a warning sounds. With **Descend if it leaves**, Cometa requests a landing more than 20% beyond the limit. Distance needs GPS and a home point. The geofence, battery landing and GPS wait are unavailable over ELRS. Permission to fly without GPS is never saved. Under **Batteries** you list yours and count their cycles.

With **MAVLink**, Cometa asks for at most 6 satellites and the autopilot checks the rest. In safe mode Cometa gives warnings without initiating a landing for low battery or a geofence breach. When ArduCopter reports a return home, Cometa lets it continue and checks both limits again if the return stops. You can still press **Land** in flight.

In **Batteries**, **Pre-fill with LAVA II 1S · 680 mAh** suggests an unused name and selects LiHV. Check the details before adding the pack. Use **Log charge** to record how you left each battery. The reminder counts 48 hours from when you marked it full. Cometa does not measure resting charge or operate the charger.

With ELRS and 1S packs, every disarm saves a session in the pack in use. Select **Log charge**, or the charge already noted, to see the duration, mAh, lowest voltage and peak current of about 200 sessions.

- **Cycles.** One is added each time you use the full capacity, in one or more flights.
- **Resistance.** The voltage lost per amp, leads included. A steady rise points to wear. It is worked out from flights that vary the current enough and start at 4.0 V or more, because low charge and cold raise it too. The entry shows the median of the last three and, from six on, the change since the first three.
- **Measured capacity.** Enter what a charger or discharger that counts mAh gives for a full cycle. If it is lower than the rated capacity, the estimate uses it.

Mark the pack **Full** after every charge: arming clears the entry, as adding a cycle by hand does.

The minimum recorded in flight can vary with motor load and is shown separately. In the simulator the log is read-only and the cockpit voltage is simulated.

### Airspace

| Block | Default | What it does |
|---|---|---|
| **ENAIRE flight zones** | all three kinds shown, once downloaded | Spain only: [ENAIRE guide](../ENAIRE.md). Not a flight authorisation |
| **Your position** | **From the internet connection** on | Sends your IP to ipwho.is or ipapi.co. It only tells which town you are in: it centers the map and serves the weather, but measures no distances. For that you need a USB GNSS receiver or, on Windows, its location |
| **Check the weather** | off | Sends your position, rounded to 1 km, to Open-Meteo. Shows the wind at 10, 80 and 120 m, and the air temperature when it is under 10 °C: in the cold the battery lasts less |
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

On Windows, if the controller works elsewhere but fails in the simulator, close Cometa and run `cometa.exe --demo-xinput`. Connect just one XInput controller and release both sticks, triggers and buttons. This uses the standard layout in the simulator and its menus, leaving saved mappings intact. Centre the sticks again when switching back to the window. **F9** closes this session. This test does not verify control of an aircraft.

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

For ELRS, the local log keeps the peak roll and pitch commands written to the radio in each direction between samples. On `[crsf] sample` lines, `attitude_seq` counts valid attitude frames in the session, even when the angles repeat. `attitude_ms` gives the time in milliseconds since the last attitude frame arrived locally (−1 until the first frame).

Each `[crsf] roll_pulse` line records the duration of a [brief roll input](#level-and-roll-alerts) in milliseconds (`duration_ms`) and its peak offset from centre in CRSF channel units (`peak_delta`, negative for left and positive for right). These values cannot measure radio latency or confirm which commands reached the aircraft.

If the stick reaches 80% in that same window but the command stays below 300 channel units, Cometa logs `[crsf] stick_pulse` without a cockpit alert. Both lines record peak horizontal right-stick travel before inversion or response curves (`stick_x`), writes to the module (`writes`), distinct controller polls used (`polls`) and the oldest reading at write time (`max_age_ms`). Distinct polls may report the same position. Sample lines also give the maximum age for each direction, such as `roll_neg_max_age_ms`.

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

**Y**, **B** to land, **View**, **Menu** and the camera only act with the DJI Neo and the simulator. **A** and **X** work with all of them. With MAVLink, only the sticks fly it. Opening a page disables flight buttons except ELRS disarm. **With ELRS control active, holding LB + RB for 0.3 s requests a real disarm even with the menu open.**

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

### Replay visual motion locally

In a [paired recording](../field-preview.md#record-a-pair) with ELRS and HDMI video, Cometa can save the board’s yaw (`attitude_yaw_deg`), the age of the attitude reading when the picture arrived (`attitude_age_s`, in seconds), its frame number (`attitude_seq`) and whether the centred control conditions were met (`motion_centered`) in `timeline.jsonl`. Attitude has a separate clock from GPS and battery reports. This helps distinguish a new reading from a repeated one. Local reception time can differ from the time the camera captured the image.

Run the example from the source root with the [build environment](../../CONTRIBUTING.md#set-up-and-check-a-change), `ffmpeg` and `ffprobe` available. Replace `FOLDER` with the folder containing `clean.mp4` and `timeline.jsonl`.

```sh
cargo run --quiet -p cometa-core --example visual_replay --locked -- "FOLDER" > motion.csv
```

The example checks frame counts and timestamps against the timeline. Each picture produces one row. Video gaps have no picture of their own and reset the analysis, as do source changes and dropped frames.

| Columns | Meaning |
|---|---|
| `pts_ms`, `sampled` | Presentation time in milliseconds. A 1 means the picture was analysed and a 0 means it fell between samples. |
| `dx`, `dy` | Background displacement as a fraction of picture width and height, positive right and down respectively. Blank without an estimate. |
| `confidence`, `support` | Match quality from 0 to 1 and the number of supporting image regions. Quality is not a probability. |
| `candidate` | The drone’s possible direction from pixels alone (`left`, `right` or `none`). |
| `state` | Result after checking orientation and controls. Only `possible_left` and `possible_right` indicate possible sustained motion. |
| `repeated` | A 1 means the luma thumbnail matches the last distinct one. This can happen with a stationary camera or frozen video. |
| `pairs`, `poses`, `dwell_ms` | Current observation progress, capped at 4 frame pairs, 3 attitude readings and 400 ms. |

The motion instrument shows these counters while it gathers evidence. When near and distant objects move at different speeds, Cometa checks for agreement on lateral direction across the picture. Turning, moving the controls or receiving two different poses with the same message number interrupts the observation. The ELRS alert is advisory. Silence does not confirm that the aircraft is stationary.

To get a JSON summary, append `--summary` after the folder and omit the CSV redirection. The summary includes sampled frames, the longest run of repeated frames in milliseconds, reasons for rejection and advisory runs. `repeated` counts all repeated samples, even if the controls or attitude prevent a motion check. Each sampled picture has exactly one entry in the `states` counts.

Older recordings can yield a `candidate` even if they lack yaw, attitude timing or control state. These sampled pictures show `no_attitude`. GPS course over ground (`heading_deg`) cannot tell you where the nose points. The example analyses a 320 × 180 copy, so results can differ from live alerts.

## The simulator

**F9** starts free flight immediately. Press it again to leave. You can also use `--demo` or choose a drone and location in **Connection › Simulator**. Disconnect the drone and capture card first. The simulator works offline and generates its own cockpit readings. Leaving restores your settings.

To explore another location, leave **F9** and open [Maps › Fly over](../mapas.md#fly-over-an-area-without-a-drone). Download an area and rehearse a plan with the free camera. Once streets are available, choose [Meteor75](../mapas.md#meteor75-on-a-saved-street) to practise manual throttle with the workshop model. After leaving the map you can [review the last run in Blackbox](bench.md#compare-logs-without-a-board) and compare it with a local file.

To repeat a simulated incident, press **F10** in the simulator and open the [incident lab](../autopilot.md#incident-lab). Change a single condition and compare the result.

Choose an interior in **F7 › Simulator** during free flight. Changing rooms returns you to the H. The minimap shows which obstacles are at your current height.

- In the **Loft**, go through the wooden doorway, fly between the dining table and the pendant light, then turn left and return along the windows.
- In the **Museum**, line up the three bronze frames. Aim for their centre at about 1.6 m. Come back along the side gallery.
- In the **Garage**, follow the arrows. The barrier runs from 1.05 to 1.20 m above the floor. Leave room for the propeller guards when passing over or under it.

Turn on **Propellers and air** to hear the room reflections and the difference between brushing the sofa and hitting metal. The WebGL 2 camera adds floor reflections and motion blur based on travel and distance. The software camera uses simpler materials. Plants and arches use approximate collision shapes. **Fly through and stop** stays in the **Workshop**.

In **Autopilot** (F10), open **Indoor flight** to plan a route in the Workshop, Loft, Museum or Garage. Choose **Direct** or **Circuit**, select a point and tap the plan to move it. You can also adjust east, north and height with the sliders. **Add** inserts a point after the selected one, up to eight. The plan highlights obstacles at the selected height.

Follow the dry river bed between sandstone walls in **Cobre**. Fly up a valley of firs towards snowy peaks in **Alba**, or explore the rocky coast of **Salina**. Touching the sea ends the attempt. All three landscapes are generated locally. Scored challenges keep their original course in El Encinar.

In **F7 › Simulator**, change the visibility to compare sunshine, clouds, fog and rain. In the WebGL 2 camera, climb above the fog and look back into the valley. Raindrops slant with the air and camera motion. Your choice lasts until you close the window and leaves thrust and traction unchanged.

Switch **Wind** on separately. Air can rise or fall over a slope and swirl in the lee of a ridge. With flight sound on, you listen from the launch pad. Nearby cliffs reflect the sound and intervening terrain muffles the motors. These are approximations for practice.

Choose **4K** under **F7 › Simulator** to render up to 3840 × 2160 with WebGL 2. Resolution adapts to the available display area and performance. Pause a 4K rehearsal to restore the full detail your display allows. Recording and analysis still use 960 × 540. Press **F10** to [rehearse a manoeuvre in 3D](../autopilot.md#prepare-and-start).

In **El Encinar** the Neo starts three metres above the H. Follow the tracks and ease off before the oak to judge the braking distance. Press **Esc** or up on the D-pad to pause. You can start on the ground on the same H, switch off the wind or mute **Propellers and air**. After pausing or changing controllers, release the keys and centre the sticks. If the active controller disconnects, choose **Continue** to resume.

To practise height control, select **Meteor75, manual throttle** in **El Encinar** and open **F7 › Simulator battery**. Choose a starting charge between 50% and 100%. The preview estimates the throttle and loaded voltage at the start of a level hover in still air. Use **Start on the ground** for takeoff practice or **Start again in the air** to start at three metres. Changing the slider only prepares the next start. Returning to the clearing keeps the remaining charge. Leaving F9 clears the selection.

Watch **Vertical** beside height. A negative reading means you are descending. Throttle is shown in tenths of a percent and stays fixed on release. Try the same movement with two different starting charges and watch how long vertical speed takes to change. Spinning idle and motor response are approximate. The hover reference applies only to the practice model.

Under **F7 › Simulator battery › Drift control**, select **Center** to remove both offsets. **Left** and **Right** set 0.8° of bank and zero pitch. Adjust roll and pitch independently from −2° to +2° in steps of 0.1°. Positive values bank right and raise the nose respectively. These offsets only affect the exercise.

Choose **Start**. If you selected **Start on the ground**, press **T** to start the simulated motors and climb with manual throttle. In the air, move a stick to begin. Hold within 50 cm of the H and between 2.75 and 3.25 m high for five consecutive seconds. The dot shows your position relative to the H. The line shows the direction and distance you would travel in 0.6 seconds at the current velocity, clipped at the rim. Both rotate with your heading. The bar on the vertical scale shows height error. The triangle shows where you would be in 0.6 seconds at your current vertical speed.

Leaving the target or using the brake resets the streak. Pausing freezes the timer and shows throttle after the curve and individual motor speeds. At low throttle the model adjusts idle using the slowest motor. Ground support also limits tilt. Returning to the clearing resets the score and keeps the remaining charge. Select **×** to remove the bias and continue free flight from the same spot.

While paused, **Compare drift** runs the next second on three copies of the simulator. One releases the sticks. The others apply 20% roll to the left or right for 0.2, 0.4 or 0.6 seconds and release. Positive values indicate right relative to the heading at pause. Move the cursor to compare height change, lateral displacement since the pause, lateral speed and distance to the pad. The first zero crossing marks when an existing lateral drift stops or reverses. Ground contact ends the trial. Going back preserves the paused position. These curves describe only the simulated model.

Pause and choose **Compare throttle inputs**. All three curves start with the same position, speed, battery and motor speeds. One releases both sticks. The others move the throttle stick halfway up or down and release it. Try **Duration** at 0.2, 0.4 and 0.6 s without leaving the pause. The shaded band marks the input. Scrub **Time** through the first second. The chart shows height gained or lost since the pause. The table adds throttle, vertical speed and horizontal distance to the H. If you were already descending at the pause, **Descent stopped** shows the first instant the descent stops and the height lost by then. Ground contact does not count as a recovery. Each curve ends at touchdown, impact or the end of manual control.

After a second of practice, **Move back** restores up to three seconds while paused or after a crash. It restores battery, motor speeds and score at that instant too. Release the sticks and choose **Resume** to try another correction. The history fills again as you fly.

In the **Workshop**, fly through the doorway and try passing under the workbench. With **Meteor75, manual throttle**, press **T** or **Y** to start the motors, then add power gradually. Releasing the stick holds the throttle setting. **Angle** helps the drone level itself and **Acro** holds its attitude. On the keyboard, in those two modes, a tap nudges the drone and holding the key takes the stick to its end. Automatic return is unavailable on the Meteor and in the workshop.

**Brake in SIM** appears only in free flight with **Meteor75, manual throttle** or **Meteor75, Angle**. Once airborne, centre roll and pitch while the drone is still moving faster than 0.1 m/s. Press the button on the left showing horizontal speed over the ground. The simulator tilts the drone against its motion for up to 3 s. Leave room to slow down.

You keep control of throttle and yaw. To cancel immediately, move roll or pitch, or press **Release brake**. Braking ends when speed drops to 0.1 m/s or less, you pause or the controller disconnects. The brake cannot hold position and wind can move the drone again. It is unavailable on real aircraft.

In either profile, use the onboard view and press **Show motion** on the bottom strip (the eye in small windows). Compare the direction suggested by the video with **SIM reference**, the simulator’s lateral ground speed in m/s relative to the nose. Opening the panel leaves the brake off.

Once airborne, you can enable **Visual brake in SIM**. Centre roll, pitch and yaw. Braking requires the video and the model to agree on the direction, with lateral speed above 0.15 m/s and at least 60% of horizontal speed. You control the throttle. The option switches itself off as soon as it triggers one braking attempt.

Closing the panel, pausing or using **Brake in SIM** cancels a pending request. If braking has already started, press **Release brake**, move roll or pitch, or pause the simulation to stop it.

Each drone shows its own camera. The Neo's is stabilised and keeps straight lines straight. The Meteor's is a fixed fisheye: the horizon bends towards the edges, the picture smears in fast turns and the sun veils it when it hits the lens.

Brushing the leaves slows the drone down. From about 250 m from the H some trees are only scenery and you fly through them. On Windows the gamepad vibrates with every knock. If one stops the motors, **Enter**, **A** on the gamepad or **Return to clearing** (**Return to the H** in the Workshop) takes you back to the H with the battery you had left. The Meteor only warns about a low battery and the geofence: coming down is up to you until 3% is left.

Use **C** or **From the ground** in the pause menu to see how steering changes when the drone faces you. This view requires free flight with WebGL. Challenges, guided exercises and video analysis use the onboard camera. **F8** clears the view. Select the frame rate to see the rendering measurements.

Open **Challenges** from the pause menu or the drone selection screen. Orbit the oak, follow the walker or land on the H in a crosswind. Each attempt starts when you first move the controls. **In frame** is the share of the course with the subject framed, at the distance and height asked for and without touching anything. **Review** shows your path. **Practise this section** lets you repeat part of your flight without changing your session record, which is kept until you close Cometa. More exercises in [Learn without a drone](../field-preview.md).

In **Review**, a dashed green line shows your **Previous best** under the same conditions. When you beat a record, compare your new path with the record you just broke. Toggle the line without moving the cursor. Section practice is excluded from the comparison.

### Fly through and stop in the Workshop

In **Connection › Simulator**, choose **Meteor75, manual throttle** and **Workshop**. Start free flight, press **Esc** or up on the D-pad to pause, then choose **Fly through and stop**. You start on the ground at the H. The bar at the bottom shows your height, a tip and your progress through each step.

1. Press **T** or **Y** and add throttle gradually. Hover over the H for one second at a height of **0.7–1.7 m**.
2. Fly slowly through the centre of the orange doorway within that height range. Start braking as you pass through the frame.
3. Hover in front of the table for one second, **4.6–5.8 m** north of the H. If you drift too fast, steady the drone again to complete the full second.

Pausing preserves your progress. Centre the sticks and release the keys when you resume. If you brush an obstacle, overshoot or land too soon, you’ll see a tip. **Retry** puts you back on the ground at the H. **Free flight** does the same and closes the exercise.

Select **Review** when paused or after the attempt. If you hit something, the trail stops at first contact. The exercise only records success or failure, so it compares your path with the **First successful attempt** in the same stick mode, Angle or Acro. The trails last until Cometa closes.

You control the simulated Meteor throughout. The exercise only measures its movement. Completing it doesn’t test the radio link or how your real drone responds.

## Where your data is kept

Flights (videos, photos, CSV, reports, sightings, positions and missions) go to the flights folder, chosen at startup in this order:

1. `flights_dir_override` in `settings.json`.
2. The `COMETA_FLIGHTS` variable.
3. A removable card or drive, in its `cometa` folder.
4. `Documents\cometa-rs` on Windows and `~/.cometa-rs` on a Mac.

Settings, credentials, profiles, controller mappings (`mandos.json`) and logs are in `%LOCALAPPDATA%\cometa-rs` (Windows) or `~/.cometa-rs`. Models are in `models` next to `cometa.exe` or in `~/.cometa-rs/models`; `COMETA_MODELS_DIR` changes the folder.

While it knows the drone's position, Cometa saves it to `ultima-posicion.json` and `posiciones-AAAA-MM-DD.csv`, useful for finding it. When a Neo session stops it also writes an `informe-*.md` report. **Settings › System › Open the folder** takes you to your data.
