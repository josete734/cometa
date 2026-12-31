# First session and safety

[Documentation](README.md) · [Castellano](../primer-vuelo.md)

## Practice without a drone

Press **F9**, or choose **Simulator** in **Connection** and press **Fly**. The simulator starts with safe mode off and works offline. Use it to rehearse take-off, landing, the geofence, battery landing and **Return home**. It does not test real video or how your aircraft behaves. The cockpit, keys and controller are explained in the [user guide](use.md).

## What has been tested

Only the first-generation DJI Neo has been used with real hardware for video and telemetry, always on the ground. **No free flight has been validated with Cometa**, no failsafe (what Cometa or the drone does when something fails) has been checked in the air, and **Land now** has not been flight-tested. ELRS was bench-tested with props off on 2026-12-18. MAVLink has only been flown in simulation, with ArduCopter and PX4. See [drone compatibility](../COMPATIBILITY.md).

## Before you fly

Follow the drone rules that apply where you are; Cometa does not check them. Keep the aircraft in sight, away from people, traffic, buildings and cables. Keep the manufacturer's controller or app as your fallback. Cometa is distributed under GPL-3.0 **without warranty**. A Neo linked to a DJI **RC-N3** cannot be reached by Cometa: unlink it and restart the drone.

With the aircraft on the ground:

1. Every connection starts in **Safe mode**: video and telemetry only, no sticks are sent. The first button on the left of the cockpit switches to **Controls active**.
2. Check that the video is live, telemetry is fresh and the two stick crosses at the bottom left follow your hands.
3. Check the battery, the GPS satellites and the home point.
4. Review **Settings › Safety**. The **First flight** profile in **Settings › Flight** limits speed to 35 %, lands at 20 % battery and sets a 30 m geofence with descent.
5. Know your keys: **T** take off, **L** land, hold **F** for 1 s to **Land now**, **Home** (on a Mac without that key, **fn+←**) to return home, from the cockpit only.

![Safety settings with the GPS, geofence and battery limits](../img/app/safety-en.webp)

With a controller and a good GPS fix, **Take off**, **T** and, on the DJI Neo, the **Y** button start the take-off without asking. **Take off without GPS** asks every time, and there is no return home and no distance limit.

Automatic descents hold minimum throttle; they are not a return. Raising the throttle cancels them. Outside the geofence the cockpit says how to come back and a warning sounds; the drone only comes down by itself with **Descend if it leaves** on.

## ELRS

Press **Enable control** with the throttle fully down and everything else centred. After the flight controller confirms arming in Acro, Angle, Horizon or Air (only Angle if you turned on **Progressive response in ANGLE**), centre both sticks and press **Start climb**. The centre holds the throttle level, not the height. On the original Legion Go with the standard XInput reader, full down reduces throttle by up to 35 percentage points per second. Releasing early holds the remaining throttle. Holding full down to zero locks it there. Other readers still cut immediately at full down. ANGLE levels the aircraft but cannot hold position. If the aircraft drifts unexpectedly, stop flight testing and check the receiver, flight mode and level reference with propellers removed. The **Min throttle** button acts immediately only with the throttle stick fully down, the remaining axes centred and buttons released. **Min throttle does not disarm**. **LB + RB for 0.3 s disarms, even in flight: the drone falls.** If the controller is lost, Cometa disarms without asking. If the whole of Cometa hangs with the drone armed, the cut takes a while. With the factory settings of ExpressLRS 4 and Betaflight 4.5, the drone repeats the last command, throttle included, for a little over 1 s. Then it centres the axes and drops the throttle to minimum, and at about 2.5 s it disarms and falls. These times come from their code and have not been measured. If only the window freezes, the controller keeps flying the drone and **LB + RB** disarms. There is no automatic take-off, landing or return, and the geofence, battery landing and GPS checks do not act.

**Disarm as soon as you land.** With AIRMODE the board keeps correcting at minimum throttle, so the motors can push against the ground and draw a lot of current. If Cometa measures 10 A or more there on a 1S pack, it refuses the next arm until you [check the motors](use.md#battery-current-and-temperature).

Do the first ELRS checks with the propellers off.

## MAVLink

ArduPilot and PX4 fly by themselves. Cometa sends them the sticks and the orders, and they decide how to carry them out. Set in the autopilot what it must do when it loses the signal.

- **Take off** starts the motors and, a few seconds later, climbs to 2 m. **Land** calls it off at any moment. An ArduPilot has to be in **Loiter**: Cometa does not change the flight mode.
- With **Controls active**, Cometa always sends the sticks, also with a menu open (centred). On ArduPilot, those of your radio do nothing meanwhile.
- **Turning safe mode on in flight** lets go of the drone: it obeys your radio or, without one, does whatever it is set to do when it loses the signal. By default, it returns home.
- **Land** centres the sticks. Let go of them. If you push one afterwards, on ArduPilot the drone moves sideways as it descends and on PX4 it stops landing.
- If you lose the link in flight, Cometa warns you and **Land** waits up to 10 s for it to come back.

The [detailed safety reference](../primer-vuelo.md) (Spanish) lists every trigger, limit and the simulated failsafe check (`--firefight`).
