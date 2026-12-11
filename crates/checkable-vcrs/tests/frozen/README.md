# Frozen answers of checkablelaw/vcrs-php

`cases/` holds what `checkablelaw/vcrs-php` at `3327f79` answers in each case of its test suite, against VCRS 0.2.0-beta.2 (`checkablelaw/vcrs` at `bbb33fd`). They were recorded on earlier commits of both with the same `src/`, `bin/`, schemas, annexes, vectors and templates; the only tests that differ are in PackageTest, whose 2 cases `check` counts out. There's one file per case, one JSON line per call the case made into the validator: its input, and its output or the exception it threw. `crates/checkable-cli/tests/frozen.rs` replays each call through `checkable-vcrs`, or a command line through `check register`, and compares.

The suite has 606 cases. 583 make a call and have a file here. The other 23 check tables, versions, a second implementation in Python and installing from Packagist, and call no engine function.

## Writing them again

`harness/` wraps each public call in a copy of VCRS for PHP. It never touches the original.

```
cp -R /path/to/vcrs-php /tmp/vcrs-php            # beside a checkablelaw/vcrs at the same version
cp harness/Log.php /tmp/vcrs-php/src/Log.php
python3 -I harness/patch.py /tmp/vcrs-php/src
mkdir /tmp/frozen && (cd /tmp/vcrs-php && VCRS_FROZEN=/tmp/frozen php vendor/bin/pest)
```

Two runs give the same bytes, except for 2 statement cases that take today's date as their default issue date. The suite gives 604 of 606 either way. The 2 that fail are PackageTest, which installs from Packagist.

A command-line case names files as `{standard}/...` for the standard's own files and `{fileN}` for a file the test wrote. The bytes of each are in its `files`.
