#!/usr/bin/env python3
"""Plants one defect at a time into the code that `unsafe` blocks rest on, and runs the tests under Miri.

Each defect takes away one thing that a proof needs. If the tests pass all the same, or fail for another
reason than the one that is expected here, this script fails.

    python3 ci/planted.py              every defect
    python3 ci/planted.py NAME ...     only these
"""

import pathlib
import subprocess
import sys

UNDEFINED = "Undefined Behavior"

# The name, the file, what stands there, what is planted, and what the tests have to say.
DEFECTS = [
    (
        "put counts a byte that it has not written",
        "src/out.rs",
        "self.state.len += bytes.len();",
        "self.state.len += bytes.len() + 1;",
        UNDEFINED,
    ),
    (
        "zeros counts bytes and does not write them",
        "src/out.rs",
        "self.next(len)?.fill(MaybeUninit::new(0));",
        "self.next(len)?;",
        UNDEFINED,
    ),
    (
        "truncate can make it longer",
        "src/out.rs",
        "self.state.len = self.state.len.min(self.start.saturating_add(len));",
        "self.state.len = self.start.saturating_add(len);",
        UNDEFINED,
    ),
    (
        "fill returns the whole buffer",
        "src/out.rs",
        "Ok(unsafe { buffer[..state.len].assume_init_mut() })",
        "Ok(unsafe { buffer.assume_init_mut() })",
        UNDEFINED,
    ),
    (
        "a part sees what stands before it",
        "src/out.rs",
        "start: self.state.len,",
        "start: self.start,",
        "a_part_sees_only_itself ... FAILED",
    ),
    (
        "nobody remembers that there was no room",
        "src/out.rs",
        "self.state.full = true;",
        "",
        "whoever_hides_that_there_was_no_room_is_found_out ... FAILED",
    ),
    (
        "a text can be any bytes",
        "src/stored.rs",
        'core::str::from_utf8(bytes).map_err(|_| Invalid::new("no UTF-8"))',
        "Ok(unsafe { core::str::from_utf8_unchecked(bytes) })",
        # To say what it has got, the test reads a text that is none, and Miri stops it there.
        "foreign_bytes_are_refused ... error: Undefined Behavior: entering unreachable code",
    ),
    (
        "nobody asks whether the processor has the instructions",
        "src/checksum.rs",
        "if processor::can() {",
        "if true {",
        UNDEFINED,
    ),
]


def tests():
    """Runs the unit tests under Miri. Returns whether they pass, and what was printed."""
    command = ["cargo", "miri", "test", "--lib", "--all-features"]
    run = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    return run.returncode == 0, run.stdout


def main(names):
    unknown = set(names) - {defect[0] for defect in DEFECTS}
    if unknown:
        sys.exit(f"there is no defect with the name {', '.join(sorted(unknown))}")

    passed, output = tests()
    if not passed:
        sys.exit(f"{output}\nthe tests fail without any defect")

    missed = []
    for name, file, there, planted, expected in DEFECTS:
        if names and name not in names:
            continue
        path = pathlib.Path(file)
        source = path.read_text()
        if source.count(there) != 1:
            sys.exit(f"{file} has not one line `{there}` any more, so this script has to change with it")
        path.write_text(source.replace(there, planted))
        try:
            passed, output = tests()
        finally:
            path.write_text(source)
        if not passed and expected in output:
            print(f"found: {name}", flush=True)
        else:
            missed.append(name)
            print(f"{output}\nNOT FOUND: {name}, or not by `{expected}`", flush=True)
    if missed:
        sys.exit(f"{len(missed)} defects were not found")


if __name__ == "__main__":
    main(sys.argv[1:])
