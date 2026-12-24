# Photos and Map

Pictures you add to Readur get a page of their own: every photo by date, the people in them, and where they were taken. A photo is still a document. It has a name, labels, links and sharing, and it is found by search.

Open **Photos** or **Map** in the bar at the top. The same is available over the [API](api-reference.md#photo-endpoints), over [MCP](mcp-guide.md#photos-and-map) and with [`readur-cli photo` and `readur-cli map`](administration/cli-tools.md#readur-cli). Each user has their own library, people and pins. Nobody else sees faces, names and pins; the photo files themselves are documents, which an administrator can open like any other.

## The library

**Library** shows photos under the month they were taken in, newest first. **Years** and **Months** show one cover each, to jump to a time. Search looks in the name, place, people, album, labels and camera, with or without Vietnamese accents.

Add photos with the button, by dropping them on the page, or any other way documents arrive: upload, a [watch folder](WATCH_FOLDER.md), a [source](sources-guide.md), MCP or the CLI. JPEG, PNG, WebP, GIF, TIFF, BMP and HEIC are read, up to 130 megapixels. Videos are not, and Readur does not edit pictures.

- **The original file is never changed.** Thumbnails and the picture on screen are separate copies, turned upright.
- **Date and place** come from what the camera wrote into the file. Without a date, the file name (`IMG_20240105_1530.jpg`) or the file's own date is used, and the photo says so. Change either for one photo or many at once, or move the time of a whole selection when the camera's clock was wrong. *Go back to what the file says* undoes it.
- **Albums** are the [groups](ai-analysis.md#groups) your documents are in, so a photo can be in several without a second copy.
- **Pictures of papers** are kept out: a scan or a photographed page with much text on it stays a document. A photo you named a face in, moved a face of or marked as a favourite stays a photo, whatever is written in it. Find them with the filter *Pictures of documents*, and move a picture that landed on the wrong side with *This is a photo* or *This is a document*. Text in a photo is kept only when it was read with some certainty: the lights of a town are no letters.

A picture that cannot be read, for example because a disk is unreachable, is tried again after a few minutes, and later once a day.

HEIC, the format of iPhones, needs the program `heif-convert`. The Docker image has it; elsewhere install the package `libheif-examples`.

## People in photos

Readur finds the faces in each photo and puts those that look alike together. **People** shows these groups. Give one a name and its photos are linked to that person's [record](people-and-organisations.md); later photos of the same person join by themselves.

- When two groups may be the same person, Readur asks. It joins only what is clearly alike by itself, so one person can have two groups until you say so. Two people in one group is the rarer mistake: open the photo and choose *This face is somebody else*.
- What you correct stays. A face you moved is not moved back.
- People who are in one photo only are left out until you ask for them. *Do not show this person* hides anyone else.

Likeness is not proof. Close relatives, small children, and faces that are small, dark or seen from the side are where mistakes happen.

### Face data stays on your server

Recognising faces runs inside Readur, on the CPU, with two small models. No picture and nothing about a face is sent anywhere, to an [AI provider](ai-analysis.md) neither. Readur stores a list of 128 numbers per face in its database, from which it tells people apart.

These numbers are biometric data. In the menu of **People** you can stop recognising faces, or delete all face data, which removes every face and turns recognition off. If you keep photos of other people, the law of your country may ask for their consent; within a family it usually does not.

### Installing the models

The Docker image has the models. Elsewhere, download them once (49 MB with those that [read Vietnamese](multi-language-ocr-guide.md#vietnamese)) and start Readur again:

```bash
scripts/fetch-models.sh
```

They go to `./models`; set [`MODELS_PATH`](configuration-reference.md#photos-and-map) to keep them somewhere else. Those for faces take about 110 MB of memory while in use. Without them everything but face recognition works. Photos read before the models were there are looked at afterwards.

## The map

**Map** shows photos where they were taken, and people and organisations at the addresses in their records: homes, birthplaces, offices, weddings. Press a pin to see what is there. The list beside the map holds every address, and those Readur could not place.

### How addresses are placed

An address is placed by its commune, district or town, from tables inside Readur. Nothing is looked up online. Names from before July 2025 are known: *phường 6, quận 10* is found in the commune it became part of. This gives the neighbourhood, not the house. Half of the communes are within 2 km of their true middle; one in twenty is more than 16 km off, the worst, in the mountains, 45 km. The panel says how exact each pin is.

**Set the exact place** moves a pin where it belongs, by name, by coordinates or by pressing the map. It counts for every record with the same address.

To have house numbers found automatically, set [`GEOCODER_URL`](configuration-reference.md#photos-and-map) to a [Nominatim](https://nominatim.org) server. **The addresses in your records are then sent to that server**, at most one a second, which is why it is off by default. A result is used only when it lies where the address says it is. The panel says whether the house was found or only its street. What you type into the search of the map is sent only when you press *Find the exact address online*. Run your own server to keep addresses at home.

### The background of the map

The background is fetched by the Readur server from [OpenStreetMap](https://www.openstreetmap.org) and kept, up to 1 GB. After 30 days a kept piece is fetched anew when it is needed. Your browser never contacts OpenStreetMap, but its operators can see which areas your server asks for. Point [`MAP_TILE_URL`](configuration-reference.md#photos-and-map) to another provider or your own tile server, or set it to nothing to turn the background off; pins still work.

OpenStreetMap's servers are run by volunteers and have a [usage policy](https://operations.osmfoundation.org/policies/tiles/). They are meant for normal use by a person, not for a busy public site.

## Data and licences

| What | From | Licence |
|------|------|---------|
| Communes and provinces of Vietnam since July 2025 | [vietnam-administrative-divisions](https://github.com/open-admin-data/vietnam-administrative-divisions) | CC BY 4.0 |
| Communes and districts before July 2025 | [vietnam-address](https://www.npmjs.com/package/vietnam-address) | MIT |
| Towns of Vietnam and cities elsewhere | [GeoNames](https://www.geonames.org) | CC BY 4.0 |
| Map background | [OpenStreetMap contributors](https://www.openstreetmap.org/copyright) | ODbL |
| Finding faces (YuNet) | [OpenCV Zoo](https://github.com/opencv/opencv_zoo) | MIT |
| Telling faces apart (SFace) | [OpenCV Zoo](https://github.com/opencv/opencv_zoo) | Apache 2.0 |

The tables were combined and corrected by `scripts/build-places.py`.
