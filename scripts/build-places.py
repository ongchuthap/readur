#!/usr/bin/env python3
"""Rebuilds the place names in src/places/data from three public datasets.

    git clone --depth 1 https://github.com/open-admin-data/vietnam-administrative-divisions vn
    npm pack all-the-cities && tar xzf all-the-cities-*.tgz && (cd package && npm install pbf@3)
    node -e 'for (const c of require("./package")) console.log([c.name, c.country, c.featureCode,
        c.loc.coordinates[1], c.loc.coordinates[0], c.population].join("\\t"))' > cities.tsv
    npm pack vietnam-address && tar xzf vietnam-address-*.tgz package/dist/data/admin.json
    scripts/build-places.py vn cities.tsv package/dist/data/admin.json

Vietnamese units (34 provinces, 3,321 communes, as of 1 July 2025): (c) jakkrapongt, CC BY 4.0.
Towns and world cities: GeoNames, CC BY 4.0. What the communes were made of: vietnam-address by
Paul Trinh, MIT. All are named in docs/photos-and-map.md.
"""
import collections
import gzip
import json
import math
import pathlib
import statistics
import sys
import unicodedata

OUT = pathlib.Path(__file__).resolve().parent.parent / "src/places/data"
SMALLEST_CITY = 15_000

# Where a province is shown when an address says no more: its seat, not the middle of its area.
SEATS = {
    "Hà Nội": (21.0285, 105.8542), "Hồ Chí Minh": (10.7769, 106.7009),
    "Hải Phòng": (20.8651, 106.6838), "Đà Nẵng": (16.0678, 108.2208),
    "Huế": (16.4637, 107.5909), "Cần Thơ": (10.0341, 105.7883),
    "Cao Bằng": (22.6657, 106.2570), "Tuyên Quang": (21.8233, 105.2140),
    "Điện Biên": (21.3860, 103.0230), "Lai Châu": (22.3964, 103.4582),
    "Sơn La": (21.3270, 103.9141), "Lào Cai": (22.4856, 103.9707),
    "Thái Nguyên": (21.5928, 105.8442), "Lạng Sơn": (21.8537, 106.7610),
    "Quảng Ninh": (20.9517, 107.0800), "Bắc Ninh": (21.1861, 106.0763),
    "Phú Thọ": (21.3227, 105.4020), "Hưng Yên": (20.6464, 106.0511),
    "Ninh Bình": (20.2539, 105.9750), "Thanh Hóa": (19.8075, 105.7764),
    "Nghệ An": (18.6734, 105.6922), "Hà Tĩnh": (18.3428, 105.9057),
    "Quảng Trị": (17.4689, 106.6223), "Quảng Ngãi": (15.1205, 108.7923),
    "Gia Lai": (13.7765, 109.2237), "Khánh Hòa": (12.2451, 109.1943),
    "Đắk Lắk": (12.6675, 108.0378), "Lâm Đồng": (11.9465, 108.4419),
    "Đồng Nai": (10.9447, 106.8243), "Tây Ninh": (10.5359, 106.4137),
    "Đồng Tháp": (10.3600, 106.3600), "Vĩnh Long": (10.2537, 105.9722),
    "An Giang": (10.0125, 105.0809), "Cà Mau": (9.1769, 105.1524),
}

# The provinces that ceased to exist on 1 July 2025: what they belong to now, and their seat.
FORMER = {
    "Hà Giang": ("Tuyên Quang", 22.8233, 104.9836), "Yên Bái": ("Lào Cai", 21.7051, 104.8728),
    "Bắc Kạn": ("Thái Nguyên", 22.1470, 105.8348), "Vĩnh Phúc": ("Phú Thọ", 21.3089, 105.6049),
    "Hòa Bình": ("Phú Thọ", 20.8172, 105.3376), "Bắc Giang": ("Bắc Ninh", 21.2731, 106.1946),
    "Thái Bình": ("Hưng Yên", 20.4463, 106.3366), "Hải Dương": ("Hải Phòng", 20.9399, 106.3309),
    "Hà Nam": ("Ninh Bình", 20.5411, 105.9139), "Nam Định": ("Ninh Bình", 20.4200, 106.1683),
    "Quảng Bình": ("Quảng Trị", 17.4689, 106.6223), "Quảng Nam": ("Đà Nẵng", 15.5736, 108.4740),
    "Kon Tum": ("Quảng Ngãi", 14.3545, 108.0076), "Bình Định": ("Gia Lai", 13.7765, 109.2237),
    "Ninh Thuận": ("Khánh Hòa", 11.5643, 108.9886), "Đắk Nông": ("Lâm Đồng", 12.0042, 107.6907),
    "Bình Thuận": ("Lâm Đồng", 10.9289, 108.1021), "Phú Yên": ("Đắk Lắk", 13.0955, 109.3209),
    "Bà Rịa - Vũng Tàu": ("Hồ Chí Minh", 10.4960, 107.1690),
    "Bình Dương": ("Hồ Chí Minh", 10.9804, 106.6519), "Bình Phước": ("Đồng Nai", 11.5350, 106.8830),
    "Long An": ("Tây Ninh", 10.5359, 106.4137), "Sóc Trăng": ("Cần Thơ", 9.6033, 105.9800),
    "Hậu Giang": ("Cần Thơ", 9.7845, 105.4701), "Bến Tre": ("Vĩnh Long", 10.2415, 106.3759),
    "Trà Vinh": ("Vĩnh Long", 9.9347, 106.3453), "Tiền Giang": ("Đồng Tháp", 10.3600, 106.3600),
    "Bạc Liêu": ("Cà Mau", 9.2851, 105.7244), "Kiên Giang": ("An Giang", 10.0125, 105.0809),
    # Gone since 2008, and still on older papers.
    "Hà Tây": ("Hà Nội", 20.9710, 105.7788), "Thừa Thiên Huế": ("Huế", 16.4637, 107.5909),
}

# Districts whose communes the dataset has elsewhere, and whose town GeoNames does not know.
CENTRES = {
    "Tân Phú Đông": (10.26, 106.66), "Phú Giáo": (11.29, 106.79),
    "An Minh": (9.62, 104.94), "Đông Hòa": (12.98, 109.33), "Đồng Phú": (11.46, 106.87),
}

# The special zones, but for Cô Tô: islands, far from what they were a part of.
ISLANDS = {
    "Vân Đồn": (21.063, 107.420), "Cát Hải": (20.732, 107.046),
    "Bạch Long Vĩ": (20.133, 107.727), "Cồn Cỏ": (17.160, 107.340), "Hoàng Sa": (16.534, 111.608),
    "Lý Sơn": (15.381, 109.117), "Trường Sa": (8.645, 111.920), "Phú Quý": (10.522, 108.938),
    "Côn Đảo": (8.687, 106.607), "Kiên Hải": (9.809, 104.637), "Phú Quốc": (10.217, 103.960),
    "Thổ Châu": (9.303, 103.476),
}

# Kinds of districts in `oldDistricts`: cities and towns with communes of their own.
CITY, TOWN = 1, 4

# The numbered districts of Ho Chi Minh City, whose names no commune kept.
DISTRICTS = {
    "Quận 1": (10.7757, 106.7004), "Quận 2": (10.7873, 106.7498), "Quận 3": (10.7843, 106.6844),
    "Quận 4": (10.7579, 106.7013), "Quận 5": (10.7540, 106.6634), "Quận 6": (10.7481, 106.6352),
    "Quận 7": (10.7340, 106.7216), "Quận 8": (10.7241, 106.6286), "Quận 9": (10.8428, 106.8287),
    "Quận 10": (10.7746, 106.6679), "Quận 11": (10.7629, 106.6500), "Quận 12": (10.8672, 106.6413),
}


Position = tuple[float, float]


def km(a: Position, b: Position) -> float:
    east = (a[1] - b[1]) * math.cos(math.radians(a[0]))
    return math.hypot(a[0] - b[0], east) * 111.2


def plain(name: str) -> str:
    letters = unicodedata.normalize("NFD", name.lower().replace("đ", "d").replace("ð", "d"))
    return "".join(c for c in letters if c.isalnum())


def corrected(communes: dict[str, Position], admin: dict, towns: list[tuple[str, Position, bool]]) -> dict[str, Position]:
    """Moves communes that lie far from the district they were made of to the middle of it.

    The dataset found its positions by name, and one in twenty is a namesake's in another
    province. Communes of one district vouch for each other, and so does the district's town;
    several with one and the same position count once.
    """
    seats = {plain(name): at for name, at in SEATS.items()}
    seats |= {plain(old): (lat, lon) for old, (_, lat, lon) in FORMER.items()}
    provinces = {code: name for code, name, *_ in admin["oldProvinces"]}
    districts = {code: (name, province) for code, name, _, province, *_ in admin["oldDistricts"]}
    made_of = collections.defaultdict(collections.Counter)
    for ward, _, _, district, *_ in admin["oldWards"]:
        for commune in admin["map"].get(ward, []):
            made_of[commune][district] += 1
    members = collections.defaultdict(list)
    for commune in communes:
        if made_of[commune]:
            members[made_of[commune].most_common(1)[0][0]].append(commune)

    home = {commune: district for district, inside in members.items() for commune in inside}

    def crowded(commune: str) -> bool:
        """What was not found by name was put in the middle of the province, on top of others."""
        at = communes[commune]
        return any(home.get(c) != home[commune] and km(at, p) < 0.8 for c, p in communes.items())

    out = dict(communes)
    for district, inside in members.items():
        name, province = districts[district]
        seat = seats[plain(provinces[province])]
        positions = [communes[c] for c in inside]
        witnesses = set(positions)
        anchors = [(at, 0.0) for at in witnesses]
        anchors += [
            (at, 9.0 if name in CENTRES else 1.5 if was_seat else 0.5)
            for town, at, was_seat in towns
            if plain(town) == plain(name) and km(at, seat) < 160
        ]
        anchor, _ = max(
            anchors,
            key=lambda a: (
                a[1] + sum(km(a[0], p) < 18 for p in witnesses),
                -statistics.median(km(a[0], p) for p in witnesses),
            ),
        )
        usual = statistics.median(km(p, anchor) for p in positions)
        reach = min(max(16.0, 2.2 * usual), 35.0)
        good = [p for p in positions if km(p, anchor) <= reach] or [anchor]
        centre = (statistics.mean(p[0] for p in good), statistics.mean(p[1] for p in good))
        for c in inside:
            away = km(communes[c], anchor)
            if away > reach or (away > 12 and crowded(c)):
                out[c] = centre
    return out


def main(vietnam: str, cities: str, divisions: str) -> None:
    data = pathlib.Path(vietnam) / "data"
    provinces = [p["name"]["local"] for p in json.loads((data / "all-province.json").read_text())]
    assert sorted(provinces) == sorted(SEATS), set(provinces) ^ set(SEATS)
    assert {new for new, *_ in FORMER.values()} <= set(provinces)
    admin = json.loads(pathlib.Path(divisions).read_text())

    towns, abroad = [], []
    for line in pathlib.Path(cities).read_text().splitlines():
        name, country, code, lat, lon, population = line.split("\t")
        at = (float(lat), float(lon))
        if country != "VN":
            if int(population) >= SMALLEST_CITY:
                abroad.append((int(population), name, country, *at))
        elif code.startswith("PPL"):
            for word in ("Thị Trấn ", "Thị Xã ", "Thành Phố "):
                name = name.removeprefix(word)
            towns.append((name.replace("Ð", "Đ"), at, code.startswith("PPLA")))

    towns += [(name, at, True) for name, at in CENTRES.items()]

    units = {w["code"]["id"]: w for w in json.loads((data / "all-ward.json").read_text())}
    found = {code: (float(w["geo"]["lat"]), float(w["geo"]["lon"])) for code, w in units.items()}
    placed = corrected(found, admin, towns)
    names = {code: w["name"]["local"].strip() for code, w in units.items()}
    placed.update({code: ISLANDS[name] for code, name in names.items() if name in ISLANDS})
    placed["07192"] = (20.972, 107.767)  # Cô Tô, of which there is another in An Giang
    communes = [
        ("commune", names[code], w["parent"]["name"]["local"], *placed[code]) for code, w in units.items()
    ]

    rows = communes + [("province", name, name, *SEATS[name]) for name in provinces]
    rows += [("former", old, new, lat, lon) for old, (new, lat, lon) in FORMER.items()]
    rows += [("district", name, "Hồ Chí Minh", *at) for name, at in DISTRICTS.items()]
    for name, at, seat in towns:
        if seat:  # of a province or district there was
            rows.append(("town", name, min(communes, key=lambda c: km(c[3:], at))[2], *at))
    # The cities and towns GeoNames has no seat for, by the commune that kept the name: whoever
    # writes "Hội An" does not mean the one in An Giang.
    known = {plain(name) for name, _, seat in towns if seat}
    for district, name, kind, *_ in admin["oldDistricts"]:
        if kind not in (CITY, TOWN) or plain(name) in known:
            continue
        now = {admin["map"].get(code, [None])[0] for code, _, _, of, *_ in admin["oldWards"] if of == district}
        for code in sorted(c for c in now if c in units and plain(names[c]) == plain(name)):
            rows.append(("town", name, units[code]["parent"]["name"]["local"], *placed[code]))

    def line(*cells: object) -> str:
        return "\t".join(f"{c:.4f}".rstrip("0").rstrip(".") if isinstance(c, float) else str(c) for c in cells)

    def packed(name: str, lines: list[str]) -> None:
        (OUT / name).write_bytes(gzip.compress(("\n".join(lines) + "\n").encode(), 9, mtime=0))

    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / "vietnam.tsv").write_text("\n".join(line(*r) for r in rows) + "\n")
    abroad.sort(key=lambda c: (-c[0], c[1]))
    packed("cities.tsv.gz", [line(*c[1:]) for c in abroad])

    # What was a commune before July 2025: its name, its district, and the line of the one it is
    # in now. Most papers have these.
    at_line = {code: i for i, code in enumerate(units)}
    districts = {code: name for code, name, *_ in admin["oldDistricts"]}
    former = {
        line(name, districts[district], at_line[admin["map"][code][0]])
        for code, name, _, district, *_ in admin["oldWards"]
        if admin["map"].get(code, [None])[0] in at_line
    }
    packed("former.tsv.gz", sorted(former))
    print(f"{len(rows)} Vietnamese places, {sum(placed[c] != found[c] for c in found)} of them moved, "
          f"{len(former)} former communes, {len(abroad)} cities")


if __name__ == "__main__":
    main(*sys.argv[1:])
