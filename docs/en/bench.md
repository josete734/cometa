# USB bench

Use **Connection › Betaflight** on macOS or Windows to check a flight controller over USB, through the MultiWii Serial Protocol (MSP). Since **2.3.2**, **Connect** checks the level without writing to the board. Only [accelerometer calibration](#calibrate-the-accelerometer) can change the board’s settings, and it requires two confirmations. The bench cannot spin motors, erase memory or flash firmware.

> **Remove the propellers and keep the aircraft disarmed.** Cometa does not block arming. Start with the flight battery disconnected. Follow [Betaflight’s safety guidance](https://betaflight.com/docs/wiki/guides/current/Safety).

The reference aircraft is the [BETAFPV Meteor75 Pro P1](https://betafpv.com/products/meteor75-pro-p1-brushless-whoop-quadcopter), a 1S whoop with an integrated ExpressLRS receiver. Cometa’s **Meteor75 Pro P1 / HD** profile reflects one configuration (Betaflight 4.5.3, `BETAFPVG473` board). Other revisions may differ. The checks have been tested with recorded data and simulated boards. **Calibration has only been tested in simulation.** A passing report cannot establish that the aircraft is safe to fly.

![USB bench with the drawing of the board and the summary of checks](../img/app/bench-en.webp)

## Practise without a board

Open **Connection › Simulator › Bench without a board** before starting the simulator. The four fictional Meteor75 Pro cases show the throttle before radio loss, during the loss and on recovery. Decide whether the bench check passed, failed or was inconclusive. The explanation identifies the evidence that matters.

Tests replay these fixed examples through the same evaluator as the USB bench. The exercise opens no ports, issues no commands and adds nothing to bench reports. Closing it clears your score. A real board needs its own checks.

## Connect

1. Exit the simulator, disconnect any flight session and close Betaflight Configurator so the USB port is free.
2. Remove the propellers, disconnect the battery and switch off the radio. Put the board on a flat surface and plug in only the USB data cable.
3. Go to **Connection › Betaflight**, select **Board** and press **Connect**. Listing the ports leaves them closed.

The bench first checks for MSP API **1.46 through 1.49** and the exact Betaflight identifier `BTFL`. If it cannot confirm both, it stops before reading the configuration. The drawing follows the board, with **Pitch** (nose up is positive), **Roll** and **Heading** below. Choose a section along the bottom. The controller’s flight buttons are inactive on the bench.

## Check the level

Rest the drone on a level surface. Make sure all motors are in a horizontal plane and the USB cable does not pull on the board. In **Summary › Accelerometer**, keep the drone still and wait for two seconds of stable readings. The thresholds apply to the absolute value of each axis.

| Roll and pitch | What to do |
|---|---|
| Both axes below 1° | No calibration needed. |
| At least one axis between 1° and 3° inclusive, neither above 3° | Repeat the measurement and check how the drone rests before deciding whether to calibrate. |
| Either axis above 3° | Calibration is blocked. Check the supporting surface, board mounting and orientation. |

### If the drone drifts when you release the sticks

Note the roll and pitch readings. Turn the drone 180° on the same surface and measure again. If the sign changes on one axis, check the slope and how the drone rests. If the offset persists, check the frame, board and accelerometer reference.

## Calibrate the accelerometer

Only the `BETAFPVG473` board (`SG47`) with Betaflight 4.5.3, API 1.46 and MSP v2 is supported. The board must be disarmed, with no battery or radio signal and consistent accelerometer and gyro readings. Wait for any axis check, failsafe check or black box download to finish.

1. In **Summary › Accelerometer**, tick the box only after removing the propellers, disconnecting the battery and switching off the radio. Check that the motors are level and leave some slack in the cable.
2. Press **Calibrate…** and read the warning. Betaflight will save the current position as level and reset the roll and pitch trims to zero.
3. Press **Calibrate and save** to confirm a second time. The dialogue expires after 30 seconds. If the window loses focus or the conditions change, Cometa cancels the confirmation.
4. Keep the drone still and connected. Cometa cancels the request if either trim is non-zero or unreadable. It rechecks board identity, power, arming status and sensor readings before sending the command once. It then waits two seconds and measures the level again.

**Level verified** means that both axes stayed below 1° during the new measurement. Check all six movements in **Axes** before disconnecting. If the offset persists, check the supporting surface and board mounting. If Cometa cannot verify the result, the board may still have saved the calibration. Check the board before trying again. Cometa does not resend the command when it reconnects.

## Summary

Read the issues first, then expand **Not checked** to see what was missing or did not apply. **What was checked is fine** means some checks were skipped. **All in order** means every check in the summary passed. The guided failsafe test has its own result.

| Check | What Cometa compares |
|---|---|
| Firmware and board | Betaflight 4.5.3 and `BETAFPVG473` |
| Sensors | Gyro and accelerometer, no barometer, compass or GPS |
| Cycle and load | 280 to 340 µs, load under 70 %, no I2C errors |
| Processor temperature | Under 70 °C |
| Arming flags | `RXLOSS` can be expected without a radio and `DSHOT_TELEM` without battery power to the speed controllers. Clear `CLI` by unplugging and plugging in again |
| At rest | Under 1° per axis as a diagnostic reference, 1 G and a still gyro |
| Battery and current | **No battery, USB only** is expected. On the 1S profile, Cometa flags readings below 3.7 V, battery warnings and measured idle current of 0.3 A or more |
| Electronic speed controllers (ESCs) | Each ESC must report usable telemetry. A lost-frame rate above 1 % triggers a warning. A motor reporting RPM while the board is disarmed triggers a fault |
| Black box | Ready and less than 75 % used |
| Modes | `ARM` AUX1 1700–2100, `ANGLE` AUX2 900–1300, `HORIZON` AUX2 1300–1700, turtle AUX3 1700–2100, `BEEPER` AUX4 1700–2100 |
| Receiver and ports | CRSF on `UART3`, `VCP` for MSP. Cometa flags disabled `TELEMETRY` and active `RX_MSP` |
| Configured failsafe | `DROP` with a 1.5 s guard period |

On a different board, Cometa can skip profile comparisons. A dash means no reading is available. Old battery readings show their age. If the board reports that it is armed, stop the check and disarm it before handling it.

The [Betaflight DShot guide](https://betaflight.com/docs/wiki/guides/current/DSHOT-RPM-Filtering) explains why the error rate can stay at zero after you disconnect the battery. If Cometa sees a battery swap while USB remains connected, it marks ESC readings as unconfirmed until a new session. Disconnect both the battery and the USB cable to restart the board before checking again. Keep the propellers off throughout the bench session. A board reporting only zeros without evidence of telemetry also gives an inconclusive reading.

- **Save the report** writes Markdown and JSON side by side. Save after completing the guided checks and before disconnecting. The files include receiver observations and failsafe evidence. The board UID and USB serial number are masked. Review the report and any logs before sharing them.
- **Look for new versions** checks GitHub on request and caches the result for 24 hours. It leaves the board’s firmware unchanged.
- The **refused** count should be zero. It counts requests rejected by Cometa’s list of permitted reads.

## Axes

The drawing asks you to move the board only after Cometa confirms that it is disarmed and running on USB power alone. The check is unavailable if the voltage sensor is disabled. A lost status or battery reading, a reported motor rotation, a change in arming or connecting a battery interrupts the exercise. Resolve the cause and start again.

With the battery disconnected and the board flat, press **Start the check**. Tilt right and left, raise and lower the nose, then turn clockwise and counterclockwise. Follow the orange outline. Aim for 25° of tilt or a 30° turn and hold until the step is marked. The minimum is 18° for tilts and 20° for turns.

When **Return to centre** appears, hold the aircraft level and still for half a second. Between turns, follow the blue cue back to the original heading as well. Wait for the next prompt before turning left. Each 12-second timer starts after the pause.

The ring shows the six results. The lower arc tracks the current movement. The right column shows the peak angle in the requested direction. For a reversed or crossed movement, the line below the step names the axis and angle measured when the problem was detected. Save the report after the check to keep the details.

An opposite direction or a response on another axis needs investigation. If a movement is too small or unclear after 12 seconds, the step remains unconfirmed. Repeat it slowly. Use **No response, skip** only when you have moved the board and seen no response.

## Receiver

**Unconfirmed** means values are available but the board has not confirmed the link state. Dimmed bars may still show values from before a signal loss.

The two sticks show the channels reported by Betaflight in the selected stick mode. With the transmitter linked, move roll, pitch and yaw through their travel and let them centre. Leave throttle down. Check that the bars and AUX switches match your actions. The markers show the range observed while linked. **Measure again** clears the measurements in Cometa.

Look for an off-centre stick, jitter at rest, throttle that stays above the board’s low threshold, or brief link losses. The counts describe USB observations. They cannot establish radio range. [ExpressLRS distinguishes signal strength from link quality](https://www.expresslrs.org/info/signal-health/). Check both on the radio.

To check a **gamepad** separately, disconnect the bench and open **Connection › BETAFPV › Try the controller without transmitting**. Compare normal and progressive ANGLE inputs for roll, pitch and yaw. This preview is unavailable while controls are being transmitted.

## Failsafe

The configured failsafe and the observed response are separate checks. [Betaflight’s failsafe guide](https://betaflight.com/docs/wiki/guides/current/Failsafe) explains the difference between channel fallback and the later flight procedure.

1. Keep the propellers off, the board disarmed and throttle down. **Start the check** requires a confirmed disarmed state and a free USB connection.
2. Follow the prompts. Cometa allows up to 60 seconds for the initial link. When prompted, switch off the transmitter and leave the sticks alone. A failsafe switch cannot substitute for signal loss.
3. Wait for the board to report the loss and for Cometa to observe the throttle. When prompted, switch the transmitter back on. Cometa allows up to 60 seconds for recovery.

The results list what was **Seen**, **Not seen** or **Wrong**. A pass requires repeated observations of a link, loss and recovery, plus a drop of at least 50 µs from a steady throttle to 1050 µs or less. If throttle was already low, the result can be **Inconclusive**. Keep it low. Never raise it to obtain a pass.

After 30 seconds without a loss indication the result depends on the available evidence. A missing USB reply alone cannot prove radio loss. An interrupted connection, missing data or an unconfirmed recovery can leave the check inconclusive. If the check fails, resolve the reported problem before flying. Even **Passed on the bench** leaves **Motors in flight** unobserved.

An inconclusive test triggers a warning even with matching settings. A failed check stays flagged until a later test passes. **Previous failure unresolved** survives a cancelled retry and a manual USB reconnection when Cometa can identify the same board. That history is discarded when you close Cometa. Save the report before disconnecting.

## Black box

The bench warns at 75% usage and shows remaining space. Full memory cannot hold more data. Download and verify the copy before erasing the memory in Betaflight. Cometa never erases it.

**Download the black box** copies the used part of the board’s flash to a local `.bbl` file. It requires MSP v2, a disarmed board and ready, non-empty flash. After you choose a file, Cometa checks the session and requests fresh arming and memory data. If either reply is missing or invalid, the copy cannot start. A disconnect invalidates the request even if the same board returns.

Finish the guided checks first. The transfer takes over the USB port and clears live readings. Cometa checks the arming state after each block, before retrying and again before saving. An armed or missing status stops the copy. A status check can only show what the board reported at that instant.

The local copy is limited to 256 MiB of used space. You can cancel it. Cometa reads back the temporary file and compares its bytes before replacing the destination. It displays the SHA-256 digest and lists each log’s size and any recorded date and voltage. **No date** means the log lacks a usable timestamp. See [Betaflight’s Blackbox guide](https://betaflight.com/docs/wiki/guides/current/Black-Box-logging-and-usage).

## Compare logs without a board

In the development build, leave F9 and disconnect any equipment. Open **Connection › Simulator › Blackbox**. Use a local log you have permission to review. This screen never opens a USB port or writes to a board. If a link was interrupted in flight, see [when practice becomes available again](../autopilot.md#with-a-device-connected).

While the simulator is locked and there is no active link, you can still open files and inspect the graphs. The example and **Simulate stick inputs** are hidden.

If a connection attempt failed, open **Connection › Simulator**. **Dismiss warning to practise** clears the message when the session is already closed. **Close failed connection** appears if a stopped or failed session is still attached and there is no indication of flight. Neither button deletes logs or clears a pending in-flight interruption.

1. Try **12 s example** without a file. The orange line is a synthetic log with motion delayed by 150 ms and half a second of missing motion data. The dashed blue line is the model's response. Choose **Align** to recover +150 ms. The gap stays empty.
2. Use **Open log** with a click, tap or **Enter** to choose a [Betaflight](https://betaflight.com/) 4 or later `.bbl`, `.bfl` or `.csv` file. Choose a session if there are several. Only available channels can be selected. Move the cursor, play at 0.25×, 1× or 2× and use **Jump to largest difference** to inspect a peak.
3. To try the recorded inputs, place the cursor at the beginning of a section, choose **Angle** or **Acro** and press **Simulate stick inputs**. This requires roll, pitch, yaw and throttle. A missing input or a discontinuity stops the simulation. Use **Next section with controls** to move past it and start another run. If short gaps are present, you can choose **Hold the last input across gaps up to 200 ms**. This is a model assumption. The viewer reports the time covered this way and keeps the break in both lines. An interval over 200 ms always stops the run.
4. After [practising with the Meteor75 on a map](../mapas.md#meteor75-on-a-saved-street), **Last practice run** opens that exercise. With a file open, **Compare with the last practice run** puts the start of the practice run at the cursor. You can forget it from the entry screen.

**Reading the chart.** Zoom in on 15, 5 or 1 second around the cursor. The arrows move the window by half its width. The vertical scale, mean absolute difference and peak follow the visible window. The comparison uses only overlapping readings. The mean is weighted by time and excludes gaps. Choose **All** to see the entire recording.

**Current, motors and disarming.** A `.bbl` or `.bfl` also shows the current, the highest and lowest motor commands, and why it disarmed. The percentages describe commands. Motor speed requires separate RPM telemetry. The graph does not measure thrust. The reason is amber when the pilot did not decide it, as in a failsafe or a runaway take-off. It may be missing if the session is longer than 3 minutes. A CSV has none of this: the current exported by `blackbox_decode` is unreliable with Betaflight 4.

**Low throttle with axes near centre.** Choose **Go to interval** to inspect the longest sustained difference in motor commands. The reader compares 100 ms blocks with at least 20 complete samples and telemetry from all four motors. The same motors must have the highest and lowest mean commands at least ten percentage points apart for at least four consecutive blocks.

Throttle after the curve must be above zero and below 20%, all three control axes within 2% of centre, each rotation rate within ±20°/s and acceleration between 0.8 and 1.2 g. The search stops at a time gap or acceleration above 2 g. The aircraft may still be resting on the ground. Motor commands alone cannot establish position, drift direction or a motor fault.

**First throttle input.** For some Betaflight 4.5.3 binary logs, the reader can estimate an equivalent lean just before the first throttle increase. It needs one stable second with centred sticks, the ANGLE switch active, a valid signal and constant rate demands. It also requires standard resolution, a known level gain and a sustained difference between motor commands during that first low-throttle interval. The rounded estimate cannot establish actual drift or determine a trim correction.

Choose **Prepare for the simulator** to keep just the two angles and log number in memory. Open **F9 › El Encinar › Meteor75, manual throttle**, then **F7 › Simulator battery › Drift control**. **Use on the ground** copies the angles and selects a ground start. Check the values and choose **Start**. **Remove** discards the saved reference and **Center** zeros both controls. Nothing is written to the board.

**Motors.** Choose **Go to interval** to review the marked period. The reader compares four motor commands with estimated rpm from bidirectional DShot telemetry and the declared pole count. It requires a binary log with a 48–2047 output range, accelerometer data and all four speed channels. Motor numbers follow the recorder.

- Before the first peak above 2 g, the reader looks for three consecutive 200 ms windows with moderate movement. It requires at least 10 more command units in both halves of each window and an average speed deficit greater than 500 rpm in the second half.
- It also flags maximum command below 10,000 rpm for at least 0.3 s when that motor previously reached 20,000 rpm and now runs below 35% of its earlier peak.

Only the longest run per motor and observation type appears. These observations help you review a recording. A clear screen cannot establish that the aircraft is safe. Load and telemetry affect readings. Disconnect power before inspecting motors and props.

**Control gaps.** Amber bands mark intervals between complete commands when samples or channels are missing. Use the arrows beside **Start of gap** and **End of gap** to browse the breaks. Those buttons take the cursor to the last complete input before the gap and the first one after it. Check what is available on either side before running the model. A sensor can still have readings inside the band.

**Align** looks for shared motion across the recording within ±2 seconds in steps of 10 ms. It keeps your current setting if the signal is ambiguous. The offset shifts the entire reference, including its voltage. Correlation measures how similar the movements are. It cannot measure radio latency. **Reset offset** restores the original timing.

**Model assumptions.** The Meteor75 Pro starts at rest with a full virtual 1S battery and no wind. It uses available angles or starts level. To compare control response, the bench holds the position fixed and removes translational velocity at every step. This avoids artificial falls and rotor wash. The reference ends at 3% simulated battery. Euler angles reconstructed by a CSV exporter are marked as estimates. A recorded quaternion takes precedence.

The selected mode applies to the whole run. The model uses ACTUAL rates of 50 °/s at centre, 45% expo, 720 °/s for roll and pitch and 540 °/s for yaw, with a tilt limit of 60° in Angle. The file leaves these settings unchanged. The model replays processed `rcCommand` inputs. These cannot reveal the physical stick direction when yaw was reversed. If the pilot switched modes, compare each section separately.

Model voltage stays hidden when the log exceeds 4.5 V or has no positive voltage. The margin helps compare readings close to the model's range. It cannot establish the cell count or certify the battery or aircraft.

**Missing CSV units.** Leave **Only data with units** selected unless you know the format. The first range covers the three axes, the second is throttle. Classic values span ±500 and 1000–2000. Raw logs with `rc_command_scale=1000` use ±1000 and 0–1000. High resolution multiplies both ranges by ten. [Betaflight App can export classic units](https://github.com/betaflight/betaflight-app/pull/5739) even for a binary log in the newer units. A manual selection fills in missing information only. Some [blackbox_decode versions](https://github.com/betaflight/blackbox-tools/blob/master/src/blackbox_decode.c) change the scale of voltage output from 4.0–4.2 logs or of millivolt exports. Cometa omits values when it detects this ambiguity. Open the binary to preserve the original scale.

**Limits and privacy.** Up to 256 MiB per file and 3 minutes per session at about 100 samples per second. The viewer reads groups of eight sessions and preserves the original numbers when it skips unreadable entries. It distinguishes reaching the time limit from a missing end marker. Small stick overruns are clipped and counted. The binary format has no per-frame checksum. Even a plausible record may contain undetected errors. Fragments too short to synchronise can be skipped.

For a command that overshoots an endpoint by up to five percentage points, the viewer limits the value and counts it. Other out-of-range readings are dropped channel by channel. The viewer reports how many samples lost readings and skips the whole sample if nothing remains. A warning about unrecognised data after a binary recording ends can mean a session header was lost. Only recognised sessions can be counted.

The local reader discards identifiers, headers and positions. Only initial attitude and timed control inputs pass to the simulator. Closing the viewer discards the imported copy and leaves the original intact.

## If something fails

- If the board is missing, check the data cable. The list is limited to recognised USB devices. If the port is busy, close Betaflight Configurator.
- If the cable comes loose, Cometa waits up to eight seconds for the board to return. Check which board is connected before repeating an interrupted check or download.
- If arming status is missing but the drawing still moves, Cometa waits for the delayed status reply and discards it. After three seconds a warning appears. Reconnect USB if the warning persists.
- **Disconnect** closes the bench and clears its readings and download summary. Saved reports and `.bbl` files stay on your computer.
