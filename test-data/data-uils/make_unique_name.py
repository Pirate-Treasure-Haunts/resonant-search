#!/usr/bin/env python3
import argparse
import os
import secrets
import zipfile
from datetime import datetime, timezone

def split_name(path: str):
    base = os.path.basename(path)
    root, ext = os.path.splitext(base)
    return root, ext

def build_new_name(orig_path: str, run_id: str, token_len: int) -> str:
    root, ext = split_name(orig_path)
    token = secrets.token_hex(token_len)  # 2*token_len hex chars
    # Safe-ish, readable, unique across runs: <run>-<token>_<origroot><ext>
    return f"{run_id}-{token}_{root}{ext}"

def main():
    ap = argparse.ArgumentParser(
        description="Rename every file in a zip to unique names, writing a new zip + mapping CSV."
    )
    ap.add_argument("input_zip", help="Path to input .zip")
    ap.add_argument("-o", "--output-zip", default=None, help="Output .zip (default: <input>_renamed.zip)")
    ap.add_argument("--prefix", default="renamed", help="Folder prefix inside output zip (default: renamed)")
    ap.add_argument("--token-bytes", type=int, default=8, help="Random token bytes (default: 8 => 16 hex chars)")
    ap.add_argument("--keep-dirs", action="store_true",
                    help="Preserve original directory structure (default: flatten into --prefix)")
    args = ap.parse_args()

    in_zip = args.input_zip
    out_zip = args.output_zip or (os.path.splitext(in_zip)[0] + "_renamed.zip")
    map_csv = os.path.splitext(out_zip)[0] + "_mapping.csv"

    # Run id gives deterministic grouping per run; token prevents collisions in same run
    run_id = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S.%fZ")

    seen = set()
    mappings = []

    with zipfile.ZipFile(in_zip, "r") as zin, zipfile.ZipFile(out_zip, "w", compression=zipfile.ZIP_DEFLATED) as zout:
        for info in zin.infolist():
            # Copy directories as-is
            if info.is_dir():
                zout.writestr(info, b"")
                continue

            orig_name = info.filename

            # Generate a unique new filename (handle rare collisions)
            while True:
                new_base = build_new_name(orig_name, run_id, args.token_bytes)
                if args.keep_dirs:
                    # Put file in same dir, but renamed
                    orig_dir = os.path.dirname(orig_name)
                    new_name = os.path.join(orig_dir, new_base).replace("\\", "/")
                else:
                    new_name = os.path.join(args.prefix, new_base).replace("\\", "/")

                if new_name not in seen:
                    seen.add(new_name)
                    break

            data = zin.read(orig_name)
            zout.writestr(new_name, data)

            mappings.append((orig_name, new_name))

    # Write mapping for traceability
    with open(map_csv, "w", encoding="utf-8", newline="") as f:
        f.write("original,new\n")
        for o, n in mappings:
            f.write(f"\"{o}\",\"{n}\"\n")

    print(f"Wrote: {out_zip}")
    print(f"Mapping: {map_csv}")
    print(f"Files renamed: {len(mappings)}")

if __name__ == "__main__":
    main()
