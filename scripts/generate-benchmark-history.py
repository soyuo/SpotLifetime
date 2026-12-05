#!/usr/bin/env python3
"""Write deterministic, synthetic Spotify Extended History JSON for benchmarks."""

import argparse
import json
import random
from datetime import datetime, timedelta, timezone
from pathlib import Path


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--records", type=int, default=1_000_000)
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    if args.records < 1:
        parser.error("--records must be positive")

    randomizer = random.Random(args.seed)
    start = datetime(2024, 1, 1, tzinfo=timezone.utc)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with args.output.open("w", encoding="utf-8", newline="\n") as output:
        output.write("[\n")
        for index in range(args.records):
            row = {
                "ts": (start + timedelta(seconds=index * 20)).isoformat().replace("+00:00", "Z"),
                "ms_played": randomizer.randrange(30_000, 360_001),
                "master_metadata_track_name": f"Track {index % 50_000:05d}",
                "master_metadata_album_artist_name": f"Artist {index % 5_000:04d}",
                "master_metadata_album_album_name": f"Album {index % 10_000:05d}",
                "spotify_track_uri": f"spotify:track:{index % 50_000:022d}",
                "platform": "Windows 11",
                "skipped": False,
            }
            if index:
                output.write(",\n")
            json.dump(row, output, separators=(",", ":"))
        output.write("\n]\n")


if __name__ == "__main__":
    main()
