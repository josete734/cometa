# Contact

[![A person in a red jacket stands on a rock with both arms raised, above a hazy mountain valley](cometa-contact.webp)](cometa-contact.mp4?raw=true)

**[Download the film](cometa-contact.mp4?raw=true)** · 60 seconds · English · MP4, 1280 × 720, 18 MB

A radio call sends Air One to the north ridge. At an old factory, Survey Two photographs a damaged roof. Each crew has to decide how far to trust the picture.

GitHub does not play videos stored in a repository, so the link downloads the file. The [dialogue](#dialogue) is written out below.

## What is real and what is not

The two missions are fiction. The aircraft and the aerial photography are real, but the shots come from different places, crews and aircraft and were edited into one story. The people and manufacturers shown have no affiliation with Cometa and do not endorse it. Cometa did not fly these aircraft or find a missing person, and nothing in the film shows that Cometa works with the drone models on screen.

The screens are from [Cometa 2.2.0](https://github.com/josete734/cometa/tree/v2.2.0), a version that was not flight-tested. Its [compatibility notes](https://github.com/josete734/cometa/blob/v2.2.0/README.md#drone-compatibility) say what was tested. In some shots the screens are placed over a filmed laptop. The other monitor views, close-ups included, were built in the edit.

### At the factory

Cometa did not classify the roofing material, and nobody has verified what it is. A photograph can document damage. It cannot confirm asbestos: that takes [a laboratory test](https://www.epa.gov/asbestos/how-do-i-know-if-i-have-asbestos-my-home-floor-tile-ceiling-tile-shingles-siding-etc). The close-up of rain on corrugated sheets shows a different roof.

The orange outline and the two circles were drawn in the edit. The click on **Mark sighting** and the confirmation on the monitor are a reconstruction. The photo was saved in a separate run through Cometa's sighting store, which kept the camera image with no coordinates and no detection boxes.

### On the ridge

The boxes and the sighting come from a local run of Cometa's detector and encounter tracker on the ridge footage. The display around them is a reconstruction.

- The test used every other frame of a short excerpt of one selected clip, as the film plays it: 24 fps, scaled to 1920 × 1080. It ran YOLO26n through ONNX Runtime and Core ML, with a confidence threshold of 40%. The 12 pictures per second on the monitor are that sampling rate, not a measurement of live performance.
- A person appeared in the detector output on all 47 samples. The tracker confirmed 45 of them and raised one new sighting. These figures describe one selected clip and say nothing about accuracy in the field.
- The aircraft was flying away when the clip was filmed. The film runs the clip backwards so that the camera closes in, and the detector analysed the frames in that order.
- The two-tone cue comes from Cometa's own sound generator. The saved sighting has no GPS position.

### In the edit

Shots were cropped, retimed and colour-matched, and screens were replaced. Some clothing was changed digitally so that the same two people could be followed across clips: a sleeve, two jackets, two caps, two packs and a pair of shorts. Faces were not altered. The model name printed on the hovering aircraft was painted out.

## Footage

The film has 32 shots cut from 25 clips, without their sound. The clips are used under the [Pexels License](https://www.pexels.com/license/) and keep it: the GPL-3.0 licence of this repository does not cover them.

| Camera credit | Footage |
| --- | --- |
| wowi allinsky | [Forest flyby and close pass](https://www.pexels.com/video/a-drone-flying-in-an-autumn-forest-15723071/) · [Low pass and departure](https://www.pexels.com/video/a-drone-flying-among-forest-trees-15733954/) · [Forest path](https://www.pexels.com/video/drone-video-of-a-forest-path-15775684/) |
| Ron Lach | [Search team radio](https://www.pexels.com/video/a-man-using-a-walkie-talkie-10350200/) · [Search dog](https://www.pexels.com/video/volunteers-walking-together-with-a-german-shepherd-dog-10363702/) · [Search party](https://www.pexels.com/video/a-man-and-a-woman-walking-on-a-forest-with-a-dog-10363707/) · [Field laptop](https://www.pexels.com/video/a-person-using-a-laptop-7873070/) · [Radio response and hand signal](https://www.pexels.com/video/volunteers-walking-with-the-dog-while-searching-in-the-forest-10363700/) |
| Florian Delée | [Cloud on the ridge](https://www.pexels.com/video/dramatic-aerial-view-of-misty-mountain-35674144/) · [Factory approach](https://www.pexels.com/video/drone-footage-of-old-buildings-14047048/) · [Roof orbit and manual sighting](https://www.pexels.com/video/drone-footage-of-an-abandoned-buildings-14047047/) |
| cottonbro studio | [Controller](https://www.pexels.com/video/close-up-of-man-holding-drone-controller-9940809/) |
| Honye Sanges | [Launch](https://www.pexels.com/video/drone-takeoff-in-lush-greenery-setting-29467965/) |
| Amar Preciado | [Climb](https://www.pexels.com/video/high-flying-drone-in-motion-against-greenery-34709265/) · [Aircraft at the wall](https://www.pexels.com/video/flying-drone-against-urban-backdrop-34709311/) |
| ste n | [Viaduct dive and first monitor feed](https://www.pexels.com/video/flying-a-drone-over-a-river-stream-4913623/) · [Flight across the trees](https://www.pexels.com/video/drone-footage-of-trees-on-a-lake-shore-2977285/) · [Flight above the river](https://www.pexels.com/video/a-river-with-a-sunset-in-the-background-5769257/) |
| Tima Miroshnichenko | [Inspector and field notes](https://www.pexels.com/video/man-using-digital-tablet-6473959/) |
| Wendy Laplume | [Rain on corrugated sheets](https://www.pexels.com/video/close-up-shot-of-rain-pouring-down-the-roof-4169229/) |
| Traveling on the Go | [Flight through the columns](https://www.pexels.com/video/fpv-drone-flying-at-high-speeds-20492686/) |
| ArtHouse Studio | [Ridge sweep, monitor feed and footage analysed in Vision](https://www.pexels.com/video/aerial-shot-of-a-landscape-8241451/) · [Raised arms on the ridge](https://www.pexels.com/video/person-standing-on-a-big-rock-8241447/) |
| Yaroslav Shuraev | [Helping hand](https://www.pexels.com/video/a-man-helping-his-partner-in-their-hiking-4763871/) · [Walk along the ridge](https://www.pexels.com/video/an-aerial-footage-of-people-hiking-4763911/) |

## Sound and type

The score, the four English voices and the outdoor sound effects were created with OpenAI Sound. Titles use [Big Shoulders](https://github.com/xotypeco/big_shoulders) and [Geist and Geist Mono](https://github.com/vercel/geist-font), all under the SIL Open Font License.

## Dialogue

- `00:00` Air One, we're missing a hiker.
- `00:02` Red jacket. Last seen on the north ridge.
- `00:05` Copy. Taking the ridge.
- `00:14` Survey Two, hold there. The gray roof.
- `00:17` I see it. Two holes, one on each side.
- `00:21` Those sheets could contain asbestos.
- `00:24` Get a photo.
- `00:25` Photo saved.
- `00:26` I'll flag it for testing.
- `00:30` We've got nothing down here. Air One?
- `00:33` Stand by.
- `00:36` Wait. Back there.
- `00:39` Red jacket. On the rocks.
- `00:42` She's got both arms up.
- `00:49` Air One, we've made contact.
- `00:51` We're bringing her home.
