//! Heights of buildings and vegetation above the ground, saved one square at a
//! time for the 3D view. They only draw: never terrain, an obstacle check or a
//! height to fly at. The survey behind them is the first PNOA-LiDAR coverage.
use super::packs::{self, Area};
use super::Point;
use crate::transfer::{self, Transfer, NETWORK};
use std::future::Future;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

/// Normalised surface model (MDSn) of the IGN, in cells of 2.5 m.
const SOURCE: &str = "https://wcs-mds.idee.es/mds";
/// Buildings, then vegetation, as everything here that comes in pairs.
const COVERAGES: [&str; 2] = ["mdsn_e025", "mdsn_v025"];
/// What the two coverages of a 1 km square take to download.
pub const ESTIMATE: u64 = 1_200_000;
/// Rounding accepted in the sides of a square, in metres. A cell is over 3.
const SLACK: f64 = 0.1;
/// The service sends 294 × 305 for 1 km.
const MAX_CELLS: usize = 512 * 512;
const MAX_BODY: usize = 4 * 1024 * 1024;
const MAX_FILE: u64 = 2 * 1024 * 1024;
const PREFIX: &str = "surfaces-";
const INVALID: &str = "El servidor no devolvió un mapa válido";

/// A square of 250 to 1000 projected metres in Spain, islands included. The
/// boxes also hold Portugal and some sea: there it is `download` that fails.
pub fn supported(area: Area) -> bool {
    let [w, s, e, n] = area.0;
    let side = e - w;
    (side - (n - s)).abs() <= SLACK
        && (250. - SLACK..=1000. + SLACK).contains(&side)
        && packs::spain()
            .iter()
            .any(|b| b.0[0] <= w && b.0[1] <= s && e <= b.0[2] && n <= b.0[3])
}

/// The square to the centimetre gives the name: rounding must not save it twice.
fn file(dir: &Path, area: Area) -> PathBuf {
    let id = crate::update::sha256_hex(format!("{:.2?}", area.0));
    dir.join(format!("{PREFIX}{}.gz", &id[..16]))
}

/// Whether this square is saved and intact. Only reads the disk.
pub fn cached(dir: &Path, area: Area) -> bool {
    Grid::open(&file(dir, area)).is_some()
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: PathBuf,
    pub area: Area,
    /// Number of u16 samples in both layers after decompression.
    pub cells: usize,
    pub bytes: u64,
    /// When it was downloaded, in Unix seconds.
    pub date: Option<i64>,
}

impl Entry {
    /// A file replaced since the folder was listed must not expand beyond
    /// the area and memory budget of that revision.
    pub fn open(&self) -> Option<Grid> {
        let grid = Grid::open(&self.path)?;
        (grid.area == self.area && grid.cells() == self.cells && grid.date() == self.date)
            .then_some(grid)
    }
}

/// The squares of the folder that can be opened, newest first.
pub fn list(dir: &Path) -> Vec<Entry> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            if !f.file_name().to_str()?.starts_with(PREFIX) {
                return None;
            }
            let path = f.path();
            let grid = Grid::open(&path)?;
            Some(Entry {
                path,
                area: grid.area,
                cells: grid.cells(),
                bytes: f.metadata().ok()?.len(),
                date: grid.date(),
            })
        })
        .collect();
    entries.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.path.cmp(&b.path)));
    entries
}

/// Saves both layers of a square in one file. If it fails or is cancelled, the
/// folder stays as it was. A square already saved does not use the network.
pub async fn download(dir: &Path, area: Area, transfer: &Transfer) -> Result<(), String> {
    ensure(dir, area, transfer, async {
        let client = client().build().map_err(|e| e.to_string())?;
        let [buildings, vegetation] = COVERAGES.map(|name| url(name, area));
        tokio::try_join!(
            fetch(&client, &buildings, transfer),
            fetch(&client, &vegetation, transfer)
        )
    })
    .await
}

async fn ensure(
    dir: &Path,
    area: Area,
    transfer: &Transfer,
    answers: impl Future<Output = Result<(Vec<u8>, Vec<u8>), String>>,
) -> Result<(), String> {
    if !supported(area) {
        return Err("Fuera de cobertura".into());
    }
    if cached(dir, area) {
        return Ok(());
    }
    let share = ((area.0[2] - area.0[0]) / 1000.).powi(2);
    transfer
        .total
        .store((ESTIMATE as f64 * share) as u64, Relaxed);
    let (buildings, vegetation) = transfer.run(answers).await?;
    let grid = Grid {
        area,
        date: super::now_unix_s(),
        layers: [
            Layer::parse(&buildings, area).ok_or(INVALID)?,
            Layer::parse(&vegetation, area).ok_or(INVALID)?,
        ],
    };
    // The service answers with zeros at sea, abroad and wherever it has no
    // data. Two empty layers must not pass for open ground.
    if grid
        .layers
        .iter()
        .all(|l| l.cells.iter().all(|&cm| cm == 0))
    {
        return Err("Sin cartografía en esta zona".into());
    }
    transfer.check()?;
    grid.save(dir)
}

/// As `transfer::client`, but the square is only ever told to the IGN: a
/// redirect is an error. The answer is small, so there is a limit for all of it.
fn client() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("Cometa/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(35))
        .timeout(Duration::from_secs(180))
}

fn url(coverage: &str, area: Area) -> String {
    const CRS: &str = "http%3A%2F%2Fwww.opengis.net%2Fdef%2Fcrs%2FEPSG%2F0%2F3857";
    let [w, s, e, n] = area.0;
    format!(
        "{SOURCE}?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCoverage&COVERAGEID={coverage}&SUBSETTINGCRS={CRS}&OUTPUTCRS={CRS}&SUBSET=x%28{w:.2}%2C{e:.2}%29&SUBSET=y%28{s:.2}%2C{n:.2}%29&FORMAT=application%2Fasc"
    )
}

async fn fetch(
    client: &reqwest::Client,
    url: &str,
    progress: &Transfer,
) -> Result<Vec<u8>, String> {
    let response = client.get(url).send().await.map_err(|_| NETWORK)?;
    let body = transfer::limited(response, MAX_BODY).await?;
    progress.received.fetch_add(body.len() as u64, Relaxed);
    Ok(body)
}

/// Centimetres above the ground by rows from the north-west corner. Zero is no
/// height: the source does not tell bare ground from missing data.
struct Layer {
    size: [u16; 2],
    cells: Vec<u16>,
}

impl Layer {
    fn new(size: [u16; 2], cells: Vec<u16>) -> Option<Self> {
        let count = usize::from(size[0]) * usize::from(size[1]);
        ((1..=MAX_CELLS).contains(&count) && cells.len() == count).then_some(Self { size, cells })
    }

    /// The answer is a multipart message: the table and two files that describe
    /// it. The table has to cover exactly the square that was asked for.
    fn parse(body: &[u8], area: Area) -> Option<Self> {
        const KEYS: [&str; 8] = [
            "ncols",
            "nrows",
            "xllcorner",
            "yllcorner",
            "dx",
            "dy",
            "cellsize",
            "nodata_value",
        ];
        // An answer cut short does not have the closing mark.
        let mut tables = std::str::from_utf8(body)
            .ok()?
            .trim_end()
            .strip_suffix("\r\n--wcs--")?
            .split("\r\n--wcs\r\n")
            .filter_map(|part| part.split_once("\r\n\r\n"))
            .filter(|(head, _)| {
                head.lines()
                    .any(|line| line.eq_ignore_ascii_case("content-type: application/asc"))
            });
        let (Some((_, table)), None) = (tables.next(), tables.next()) else {
            return None;
        };
        let mut words = table.split_ascii_whitespace().peekable();
        let mut header = [None; KEYS.len()];
        while let Some(key) = words.next_if(|w| w.starts_with(|c: char| c.is_ascii_alphabetic())) {
            let at = KEYS.iter().position(|k| k.eq_ignore_ascii_case(key))?;
            let value: f64 = words.next()?.parse().ok()?;
            if header[at].replace(value).is_some() {
                return None;
            }
        }
        let [cols, rows, west, south, dx, dy, cell, missing] = header;
        let (cols, rows, west, south) = (cols?, rows?, west?, south?);
        let (dx, dy) = (dx.or(cell)?, dy.or(cell)?);
        let size = [cols, rows].map(|n| n as u16);
        let edges = [west, south, west + cols * dx, south + rows * dy];
        if size.map(f64::from) != [cols, rows]
            || !edges
                .iter()
                .zip(area.0)
                .all(|(a, b)| (a - b).abs() <= SLACK)
        {
            return None;
        }
        let cells = words
            .take(MAX_CELLS + 1)
            .map(|word| {
                let height: f64 = word.parse().ok()?;
                // Nothing in Spain is this tall, but the marks for missing data
                // are. A negative one becomes zero in the conversion.
                let known = height < 650. && Some(height) != missing;
                Some(if known {
                    (height * 100.).round() as u16
                } else {
                    0
                })
            })
            .collect::<Option<_>>()?;
        Self::new(size, cells)
    }
}

/// A saved square, in memory. Points are in EPSG:3857, y to the north.
pub struct Grid {
    area: Area,
    date: i64,
    layers: [Layer; 2],
}

impl Grid {
    fn cells(&self) -> usize {
        self.layers.iter().map(|layer| layer.cells.len()).sum()
    }

    fn date(&self) -> Option<i64> {
        (self.date > 0).then_some(self.date)
    }

    /// `None` when the file is damaged or its name is that of another square.
    pub fn open(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > MAX_FILE {
            return None;
        }
        let raw = packs::inflate(&std::fs::read(path).ok()?).ok()?;
        let (head, body) = raw.split_at(raw.iter().position(|&b| b == b'\n')?);
        let (area, date, [first, second]): (Area, i64, [[u16; 2]; 2]) =
            serde_json::from_slice(head).ok()?;
        if body.len() > 1 + 4 * MAX_CELLS || !supported(area) || file(path.parent()?, area) != path
        {
            return None;
        }
        let (cells, []) = body[1..].as_chunks::<2>() else {
            return None;
        };
        let (buildings, vegetation) =
            cells.split_at_checked(usize::from(first[0]) * usize::from(first[1]))?;
        let layer = |size, cells: &[[u8; 2]]| {
            Layer::new(size, cells.iter().map(|b| u16::from_le_bytes(*b)).collect())
        };
        Some(Self {
            area,
            date,
            layers: [layer(first, buildings)?, layer(second, vegetation)?],
        })
    }

    /// One line of JSON (square, date, size of each layer) and the cells of
    /// both, compressed. The checksum of gzip finds any damage on opening.
    fn save(&self, dir: &Path) -> Result<(), String> {
        let sizes = self.layers.each_ref().map(|layer| layer.size);
        let mut raw =
            serde_json::to_vec(&(self.area, self.date, sizes)).map_err(|e| e.to_string())?;
        raw.push(b'\n');
        for cm in self.layers.iter().flat_map(|layer| &layer.cells) {
            raw.extend(cm.to_le_bytes());
        }
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        gz.write_all(&raw)
            .and_then(|()| gz.finish())
            .and_then(|bytes| crate::cred::atomic_write(&file(dir, self.area), &bytes))
            // `tempfile` adds the folder of the user to the reason.
            .map_err(|e| e.to_string().split(" at path ").take(1).collect())
    }

    /// Metres from the ground to the roof at `xy`. `None` where there is no
    /// building or outside the square.
    pub fn building(&self, xy: Point) -> Option<f64> {
        self.height(&self.layers[0], xy)
    }

    /// The same for the top of the vegetation.
    pub fn vegetation(&self, xy: Point) -> Option<f64> {
        self.height(&self.layers[1], xy)
    }

    /// The cell that holds the point. Blending neighbours would slope the walls.
    fn height(&self, layer: &Layer, [x, y]: Point) -> Option<f64> {
        let [w, s, e, n] = self.area.0;
        if !(w..=e).contains(&x) || !(s..=n).contains(&y) {
            return None;
        }
        let at = |part: f64, count: u16| ((part * f64::from(count)) as u16).min(count - 1);
        let [cols, rows] = layer.size;
        let (col, row) = (at((x - w) / (e - w), cols), at((n - y) / (n - s), rows));
        let cm = layer.cells[usize::from(row) * usize::from(cols) + usize::from(col)];
        (cm > 0).then(|| f64::from(cm) / 100.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfer::CANCELLED;
    use std::fmt::Write as _;

    /// Round numbers in the middle of the country, not a place.
    const AREA: Area = Area([-300_000., 4_800_000., -299_750., 4_800_250.]);
    const ELSEWHERE: Area = Area([-300_000., 4_801_000., -299_000., 4_802_000.]);

    fn run<T>(work: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(work)
    }

    /// An answer as the service writes them, with made-up heights.
    fn answer(area: Area, size: [usize; 2], height: impl Fn(usize, usize) -> f64) -> String {
        let [w, s, e, n] = area.0;
        let [cols, rows] = size;
        let mut table = format!(
            "ncols        {cols}\nnrows        {rows}\nxllcorner    {w:.12}\nyllcorner    {s:.12}\ndx           {:.12}\ndy           {:.12}\n",
            (e - w) / cols as f64,
            (n - s) / rows as f64
        );
        for row in 0..rows {
            for col in 0..cols {
                write!(table, " {:.3}", height(col, row)).unwrap();
            }
            table.push('\n');
        }
        let part = |kind: &str, name: &str, data: &str| {
            format!("\r\n--wcs\r\nContent-Type: {kind}\r\nContent-Description: coverage data\r\nContent-Transfer-Encoding: binary\r\nContent-ID: coverage/{name}\r\nContent-Disposition: INLINE; filename={name}\r\n\r\n{data}")
        };
        let other = "application/octet-stream";
        [
            part("application/asc", "out.asc", &table),
            part(other, "out.asc.aux.xml", "<PAMDataset>\n</PAMDataset>\n"),
            part(other, "out.prj", "PROJCS[\"Mercator\"]"),
            "\r\n--wcs--\r\n".into(),
        ]
        .concat()
    }

    /// Three by two cells of buildings, north row first, and two by five of trees.
    fn town(area: Area) -> (Vec<u8>, Vec<u8>) {
        let roofs = [[10., 11., 12.346], [0., 21., 22.]];
        (
            answer(area, [3, 2], |col, row| roofs[row][col]).into(),
            answer(area, [2, 5], |col, row| (col * row) as f64).into(),
        )
    }

    fn save(dir: &Path, area: Area) -> Result<(), String> {
        let tx = Transfer::default();
        run(ensure(dir, area, &tx, async { Ok(town(area)) }))
    }

    fn contents(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        let files = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path());
        let mut files: Vec<_> = files
            .map(|p| (p.clone(), std::fs::read(p).unwrap()))
            .collect();
        files.sort();
        files
    }

    #[test]
    fn only_small_squares_of_spain_are_supported() {
        let square = |xy, side| Area::from_view(xy, side, side);
        for b in packs::spain() {
            let [w, s, e, n] = b.0;
            for side in [250., 1_000., 250. - 1e-6, 1_000. + 1e-6] {
                let area = square([(w + e) / 2., (s + n) / 2.], side);
                assert!(supported(area), "{b:?} {side}");
            }
        }
        for side in [0., 249., 1_001., 4_000., -500., f64::NAN, f64::INFINITY] {
            assert!(!supported(square([AREA.0[0], AREA.0[1]], side)), "{side}");
        }
        for gps in [[0., 0.], [48., 2.], [33., -7.], [27., -14.], [-40., -4.]] {
            let area = square(super::super::project(gps), 500.);
            assert!(!supported(area), "{gps:?}");
        }
        let [w, s, e, n] = AREA.0;
        for area in [
            [w, s, e + 1., n],
            [w, s, e, n - 1.],
            [e, s, w, n],
            [e, n, w, s],
            [f64::NAN, s, e, n],
            [w, s, e, f64::INFINITY],
        ] {
            assert!(!supported(Area(area)), "{area:?}");
        }
        // The Canaries: no other box touches theirs.
        let [w, s, e, n] = packs::spain()[2].0;
        for ([x, y], [right, up]) in [([w, s], [-1., -1.]), ([e - 250., n - 250.], [1., 1.])] {
            let moved = |dx, dy| supported(Area([x + dx, y + dy, x + dx + 250., y + dy + 250.]));
            assert!(moved(0., 0.) && moved(-right, -up));
            assert!(!moved(right, 0.) && !moved(0., up));
        }
    }

    #[test]
    fn the_same_square_is_one_request_and_one_file() {
        assert_eq!(
            url(COVERAGES[0], AREA),
            "https://wcs-mds.idee.es/mds?SERVICE=WCS&VERSION=2.0.1&REQUEST=GetCoverage&COVERAGEID=mdsn_e025&SUBSETTINGCRS=http%3A%2F%2Fwww.opengis.net%2Fdef%2Fcrs%2FEPSG%2F0%2F3857&OUTPUTCRS=http%3A%2F%2Fwww.opengis.net%2Fdef%2Fcrs%2FEPSG%2F0%2F3857&SUBSET=x%28-300000.00%2C-299750.00%29&SUBSET=y%284800000.00%2C4800250.00%29&FORMAT=application%2Fasc"
        );
        let dir = Path::new("maps");
        // Another name would leave behind every square already saved.
        assert_eq!(file(dir, AREA), dir.join("surfaces-e6bdc94d997dd079.gz"));
        for (moved, same) in [(1e-6, true), (-1e-6, true), (1., false)] {
            let area = Area(AREA.0.map(|v| v + moved));
            assert_eq!(file(dir, area) == file(dir, AREA), same);
            assert_eq!(url(COVERAGES[1], area) == url(COVERAGES[1], AREA), same);
        }
    }

    #[test]
    fn heights_are_those_of_the_cell_under_the_point() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), AREA).unwrap();
        let grid = Grid::open(&file(dir.path(), AREA)).unwrap();
        let [w, s, e, n] = AREA.0;
        for (at, height) in [
            ([w, n], Some(10.)),
            ([w + 83.3, n - 124.9], Some(10.)),
            ([w + 83.4, n - 1.], Some(11.)),
            ([e - 1., n - 1.], Some(12.35)),
            ([w + 1., s + 1.], None),
            ([w + 83.4, n - 125.1], Some(21.)),
            ([e, s], Some(22.)),
            ([w - 0.01, n], None),
            ([e + 0.01, n], None),
            ([w, n + 0.01], None),
            ([e, s - 0.01], None),
            ([f64::NAN, n], None),
            ([w, f64::INFINITY], None),
        ] {
            assert_eq!(grid.building(at), height, "{at:?}");
        }
        assert_eq!(grid.vegetation([e - 1., s + 49.]), Some(4.));
        assert_eq!(grid.vegetation([e - 1., s + 51.]), Some(3.));
        assert_eq!(grid.vegetation([w + 1., s + 49.]), None);
        assert_eq!(grid.vegetation([e - 1., n - 1.]), None);
    }

    #[test]
    fn a_wrong_answer_is_not_a_place_without_buildings() {
        let good = String::from_utf8(town(AREA).0).unwrap();
        let parse = |text: &str| Layer::parse(text.as_bytes(), AREA);
        assert!(parse(&good).is_some());
        let with = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            good.replacen(from, to, 1)
        };
        // Their cells are as wide as needed to cover the square all the same.
        let columns = |n: f64| {
            with("83.333333333333", &format!("{:.12}", 250. / n)).replacen(
                "ncols        3",
                &format!("ncols        {n}"),
                1,
            )
        };
        assert_eq!(columns(3.), good);
        let table = good.find("ncols").unwrap()
            ..good
                .find("\r\n--wcs\r\nContent-Type: application/octet")
                .unwrap();
        for (what, bad) in [
            ("nothing", String::new()),
            ("a page", "<html><body>200 OK</body></html>".into()),
            ("a bare table", good[table].into()),
            ("cut at the end", good[..good.len() - 4].into()),
            (
                "cut in the table",
                good[..good.find(" 21.000").unwrap()].into(),
            ),
            ("no table", with("application/asc", "image/tiff")),
            (
                "two tables",
                with("application/octet-stream", "application/asc"),
            ),
            ("a cell less", with(" 21.000", "")),
            ("a cell more", with(" 21.000", " 21.000 21.000")),
            ("a word", with(" 21.000", " 21,000")),
            ("a header twice", with("nrows ", "ncols 3\nnrows ")),
            ("a header missing", with("nrows        2\n", "")),
            ("an unknown header", with("dy  ", "dz 1\ndy  ")),
            ("a header without value", with("dy  ", "dy dy  ")),
            ("no columns", columns(0.)),
            ("half a column", columns(3.5)),
            ("minus three columns", columns(-3.)),
            ("2^16 + 3 columns", columns(65_539.)),
            ("no corner", with("-300000.0", "nan -300000.0")),
            (
                "a corner that is not a number",
                with("-300000.000000000000", "nan"),
            ),
            ("a cell too far west", with("-300000.0", "-300083.0")),
            ("a cell too far south", with("4800000.0", "4799875.0")),
            ("wider cells", with("83.333", "84.333")),
            ("lower cells", with("125.000", "124.000")),
        ] {
            assert!(parse(&bad).is_none(), "{what}");
        }
        let mut binary = good.clone().into_bytes();
        binary[good.find(" 21.000").unwrap()] = 0xff;
        assert!(Layer::parse(&binary, AREA).is_none());
        assert!(Layer::parse(good.as_bytes(), ELSEWHERE).is_none());
        assert!(parse(&answer(AREA, [512, 512], |_, _| 1.)).is_some());
        assert!(parse(&answer(AREA, [513, 512], |_, _| 1.)).is_none());
    }

    #[test]
    fn square_cells_and_marks_for_missing_data_are_understood() {
        let values = [[255., -9999.], [f64::from(f32::MAX), 7.]];
        let text = answer(AREA, [2, 2], |col, row| values[row][col]);
        let pair = "dx           125.000000000000\ndy           125.000000000000\n";
        assert!(text.contains(pair));
        let one = "cellsize     125.000000000000\nNODATA_value 255\n";
        for (text, cells) in [
            (text.clone(), [25_500, 0, 0, 700]),
            (text.replace(pair, one), [0, 0, 0, 700]),
            (text.replace("-9999.000", "nan"), [25_500, 0, 0, 700]),
        ] {
            assert_eq!(Layer::parse(text.as_bytes(), AREA).unwrap().cells, cells);
        }
    }

    #[test]
    fn an_empty_place_is_an_error_but_an_empty_layer_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let tx = Transfer::default();
        let zeros = || Vec::from(answer(AREA, [3, 2], |_, _| 0.));
        let nothing = ensure(dir.path(), AREA, &tx, async { Ok((zeros(), zeros())) });
        assert_eq!(run(nothing).unwrap_err(), "Sin cartografía en esta zona");
        assert!(contents(dir.path()).is_empty());
        let trees = ensure(dir.path(), AREA, &tx, async { Ok((zeros(), town(AREA).1)) });
        run(trees).unwrap();
        assert!(cached(dir.path(), AREA));
        assert_eq!(tx.progress().1, ESTIMATE / 16);
    }

    #[test]
    fn a_failed_or_cancelled_download_leaves_the_folder_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        std::fs::write(file(dir, AREA), b"damaged").unwrap();
        save(dir, ELSEWHERE).unwrap();
        let before = contents(dir);
        let page = || b"<html>https://example.org/?x=1</html>".to_vec();
        let (roofs, trees) = town(AREA);
        for (answers, why) in [
            (Ok((roofs.clone(), page())), INVALID),
            (Ok((page(), trees.clone())), INVALID),
            (Ok(town(ELSEWHERE)), INVALID),
            (Err(NETWORK.to_string()), NETWORK),
        ] {
            let tx = Transfer::default();
            assert_eq!(
                run(ensure(dir, AREA, &tx, async { answers })).unwrap_err(),
                why
            );
            assert_eq!(contents(dir), before);
        }
        // While waiting for the network, and with both answers already here.
        for waiting in [true, false] {
            let tx = Transfer::default();
            let work = ensure(dir, AREA, &tx, async {
                tx.cancel();
                if waiting {
                    std::future::pending::<()>().await;
                }
                Ok((roofs.clone(), trees.clone()))
            });
            let limit = Duration::from_secs(2);
            let result = run(async { tokio::time::timeout(limit, work).await }).unwrap();
            assert_eq!(result.unwrap_err(), CANCELLED);
            assert_eq!(contents(dir), before);
        }
        assert!(!cached(dir, AREA));
        save(dir, AREA).unwrap();
        let repaired = contents(dir);
        assert_eq!(repaired.len(), 2);
        assert!(cached(dir, AREA) && cached(dir, ELSEWHERE));
        // A saved square is neither asked for nor written again.
        let tx = Transfer::default();
        run(ensure(dir, AREA, &tx, async { panic!("already saved") })).unwrap();
        assert_eq!(contents(dir), repaired);
        let far = Area::from_view([0., 0.], 500., 500.);
        let refused = run(ensure(dir, far, &tx, async { panic!("not in Spain") }));
        assert_eq!(refused.unwrap_err(), "Fuera de cobertura");
    }

    #[test]
    fn the_list_has_every_good_square_once_and_the_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        assert!(list(&dir.join("missing")).is_empty());
        for area in [AREA, ELSEWHERE, AREA] {
            save(dir, area).unwrap();
        }
        let now = super::super::now_unix_s();
        assert!((0..60).contains(&(now - list(dir)[0].date.unwrap())));
        let saved = file(dir, AREA);
        std::fs::copy(&saved, dir.join("surfaces-0123456789abcdef.gz")).unwrap();
        std::fs::copy(&saved, saved.with_extension("part")).unwrap();
        std::fs::write(dir.join("dem-0123456789abcdef.pmtiles"), b"other").unwrap();
        std::fs::create_dir(dir.join("surfaces-folder")).unwrap();
        let mut abroad = Grid::open(&saved).unwrap();
        abroad.area = Area::from_view([0., 0.], 500., 500.);
        abroad.save(dir).unwrap();
        for order in [[AREA, ELSEWHERE], [ELSEWHERE, AREA]] {
            for (area, date) in order.into_iter().zip([7, 0]) {
                let mut grid = Grid::open(&file(dir, area)).unwrap();
                grid.date = date;
                grid.save(dir).unwrap();
            }
            let entries = list(dir);
            let found: Vec<_> = entries.iter().map(|e| (e.area, e.date)).collect();
            assert_eq!(found, [(order[0], Some(7)), (order[1], None)]);
            for entry in entries {
                assert_eq!(entry.path, file(dir, entry.area));
                assert_eq!(entry.bytes, entry.path.metadata().unwrap().len());
            }
        }
    }

    #[test]
    fn an_existing_index_does_not_open_a_larger_replacement() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), AREA).unwrap();
        let original = list(dir.path()).pop().unwrap();
        assert_eq!(original.cells, 16);
        let mut grid = original.open().unwrap();
        grid.layers[0] = Layer::new([32, 32], vec![300; 1024]).unwrap();
        grid.save(dir.path()).unwrap();
        assert!(original.open().is_none());
        let renewed = list(dir.path()).pop().unwrap();
        assert_eq!(renewed.cells, 1034);
        assert!(renewed.open().is_some());
        grid.date += 1;
        grid.save(dir.path()).unwrap();
        assert!(renewed.open().is_none());
    }

    #[test]
    fn a_damaged_or_foreign_file_never_opens() {
        let dir = tempfile::tempdir().unwrap();
        let path = file(dir.path(), AREA);
        // Not compressed, so that one byte of a cell can be found and changed.
        let pack = |sizes: &str, cells: usize| {
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::none());
            let area = serde_json::to_string(&AREA).unwrap();
            writeln!(gz, "[{area},7,{sizes}]").unwrap();
            gz.write_all(&vec![9; cells]).unwrap();
            gz.finish().unwrap()
        };
        let sizes = "[[3,2],[2,5]]";
        let good = pack(sizes, 32);
        std::fs::write(&path, &good).unwrap();
        assert!(cached(dir.path(), AREA), "the damage below is the only one");
        let changed = |at: usize| {
            let mut bytes = good.clone();
            bytes[at] ^= 1;
            bytes
        };
        for (what, bytes) in [
            ("empty", Vec::new()),
            ("cut short", good[..good.len() - 1].to_vec()),
            (
                "a cell changed",
                changed(good.windows(4).position(|w| w == [9; 4]).unwrap()),
            ),
            ("the checksum changed", changed(good.len() - 5)),
            ("a cell less", pack(sizes, 30)),
            ("half a cell more", pack(sizes, 33)),
            ("a cell more", pack(sizes, 34)),
            ("no columns", pack("[[0,2],[4,4]]", 32)),
            ("impossible sizes", pack("[[65535,65535],[2,5]]", 32)),
            ("one layer", pack("[[4,4]]", 32)),
            ("no line of its own", pack(sizes, 32)[..40].to_vec()),
            (
                "too big",
                [good.clone(), vec![0; MAX_FILE as usize]].concat(),
            ),
        ] {
            std::fs::write(&path, bytes).unwrap();
            assert!(Grid::open(&path).is_none(), "{what}");
            assert!(!cached(dir.path(), AREA), "{what}");
            assert!(list(dir.path()).is_empty(), "{what}");
        }
    }

    /// One answer from this computer, and the request that it got.
    fn serve(reply: Vec<u8>) -> (String, std::thread::JoinHandle<String>) {
        use std::io::Read as _;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/mds?x=1", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 4096];
            let read = socket.read(&mut request).unwrap();
            let _ = socket.write_all(&reply);
            String::from_utf8_lossy(&request[..read]).into_owned()
        });
        (address, server)
    }

    #[test]
    fn the_request_is_not_redirected_and_its_answer_is_bounded() {
        let trap = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        trap.set_nonblocking(true).unwrap();
        let elsewhere = format!("http://{}/", trap.local_addr().unwrap());
        let tx = Transfer::default();
        let secure = client().build().unwrap();
        assert_eq!(run(fetch(&secure, &elsewhere, &tx)).unwrap_err(), NETWORK);
        let client = client().https_only(false).build().unwrap();
        let endless = [&b"HTTP/1.1 200 OK\r\n\r\n"[..], &vec![b' '; MAX_BODY + 1]].concat();
        for (reply, result) in [
            (
                format!("HTTP/1.1 302 Found\r\nLocation: {elsewhere}\r\nContent-Length: 0\r\n\r\n")
                    .into(),
                Err("HTTP 302"),
            ),
            (
                b"HTTP/1.1 500 No\r\nContent-Length: 4\r\n\r\npage".to_vec(),
                Err("HTTP 500"),
            ),
            (
                b"HTTP/1.1 200 OK\r\nContent-Length: 9000000\r\n\r\n".to_vec(),
                Err("Respuesta demasiado grande"),
            ),
            (endless, Err("Respuesta demasiado grande")),
            (
                b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\ncut".to_vec(),
                Err(NETWORK),
            ),
            (
                b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nwhole".to_vec(),
                Ok(&b"whole"[..]),
            ),
        ] {
            let (address, server) = serve(reply);
            let got = run(fetch(&client, &address, &tx));
            assert_eq!(got.as_deref().map_err(String::as_str), result);
            assert!(server
                .join()
                .unwrap()
                .starts_with("GET /mds?x=1 HTTP/1.1\r\n"));
        }
        assert!(trap.accept().is_err(), "another server was contacted");
        assert_eq!(tx.progress().0, 5);
    }

    #[cfg(unix)]
    #[test]
    fn a_disk_error_does_not_tell_the_folder() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir().unwrap();
        let mode = |mode| {
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(0o500);
        let denied = std::fs::write(dir.path().join("probe"), b"").is_err();
        let result = save(dir.path(), AREA);
        mode(0o700);
        // Nothing is denied to root, the user of some containers.
        if denied {
            let why = result.unwrap_err();
            assert!(why.ends_with("(os error 13)"), "{why}");
        }
    }

    /// Opt in with a folder ending in surfaces-test and a public square,
    /// `[west,south,east,north]` in EPSG:3857, never a personal position.
    #[test]
    #[ignore = "explicit network download of one square"]
    fn real_download() {
        let dir = PathBuf::from(std::env::var_os("COMETA_SURFACES_TEST").unwrap());
        assert!(dir.ends_with("surfaces-test"));
        let area: Area =
            serde_json::from_str(&std::env::var("COMETA_SURFACES_AREA").unwrap()).unwrap();
        let tx = Transfer::default();
        run(download(&dir, area, &tx)).unwrap();
        assert!(cached(&dir, area));
        let entry = list(&dir)
            .into_iter()
            .find(|e| e.path == file(&dir, area))
            .unwrap();
        println!("received {:?} saved {}", tx.progress(), entry.bytes);
    }
}
