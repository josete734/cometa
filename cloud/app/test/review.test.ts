import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import "../../../site/review.js";

const {readCsv, analyse, indexAt} = globalThis.CometaReview;

test("the public replay uses the same seconds, extrema and GPS as the packaged sample", () => {
  const csv = readFileSync(new URL("../../../docs/examples/oaks.csv", import.meta.url), "utf8");
  const {rows, skipped} = readCsv(csv);
  assert.equal(skipped, 0);
  assert.equal(rows.length, 273);
  assert.equal(rows.at(-1).t, 272);
  const {points,stats,distance} = analyse(rows);
  assert.equal(points.size, 273);
  assert.equal(Math.round(distance), 858);
  assert.equal(stats.alt.high.t, 94);
  assert.equal(stats.speed.high.t, 40);
  assert.equal(stats.batt.low.t, 265);
  assert.equal(stats.age.high.t, 194);
  assert.equal(indexAt(rows, 111.999), 111);
  assert.equal(indexAt(rows, 112), 112);
  assert.equal(indexAt(rows, 272), 272);
});

test("do not turn missing cells into zeros or mix clock resets into one track", () => {
  const {rows, skipped} = readCsv("\uFEFFts_ms,alt_m,speed_ms,batt_soc\r\n1000,,0,99\r\n1000,7,2,70\n3000,6,,800\n1500,2,8,7");
  assert.equal(skipped, 2);
  assert.deepEqual(rows.map(r => r.t), [0,2]);
  assert.equal(rows[0].alt, undefined);
  assert.equal(rows[0].speed, 0);
  assert.equal(rows[1].batt, undefined);
  assert.equal(analyse(rows).stats.speed.max, 0);
  assert.equal(analyse(rows).points.size,0);
});

test("the older of the OSD and link readings expires telemetry and splits the GPS path", () => {
  const {rows} = readCsv("ts,lat,lon,alt_m,sats,link_age_ms,osd_age_ms\n0,1,1,20,4,50,1000\n1,1,2,22,4,2,1001\n2,1,3,21,4,5,10\n8,1,4,0,9,10,5\n9,1,5,3,0,1,2");
  assert.equal(rows[1].age,1001);
  assert.equal(rows[1].alt,undefined);
  assert.equal(rows[1].lat,undefined);
  assert.equal(rows[4].lat,undefined);
  const data = analyse(rows);
  assert.equal(data.stats.alt.max,21);
  assert.equal(data.paths.length,3);
  assert.equal(data.distance,0);
});

test("the map takes the short path across the date line", () => {
  const {rows} = readCsv("ts,lat,lon\n0,0,179.999\n1,0,-179.999");
  assert.equal(Math.round(analyse(rows).distance),223);
});

test("reject empty, malformed and oversized recordings", () => {
  for (const csv of ["", "ts,alt_m\n0,1", "ts,ts,alt_m\n1,3,4\n2,4,6", "ts,alt_m\n0,\n1,NaN", "date,lon\n1,2\n2,3"]) {
    assert.throws(() => readCsv(csv), /format/);
  }
  assert.throws(() => readCsv("ts,alt_m\n" + "0,1\n".repeat(100001)), /size/);
});
