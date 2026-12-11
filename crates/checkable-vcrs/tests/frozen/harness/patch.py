"""Harness only: wraps the public calls of a scratch copy of vcrs-php in Log::call."""
import re
import sys
from pathlib import Path

src = Path(sys.argv[1])

WRAPS = {
    'Canonical.php': [
        ('json', 'mixed $value', 'string', "'canonical.json', ['value' => $value], fn () => self::json__orig($value)"),
        ('fingerprint', 'stdClass $record', 'string', "'canonical.fingerprint', ['record' => $record], fn () => self::fingerprint__orig($record)"),
        ('manifest', 'stdClass $export, string $root', 'stdClass', "'canonical.manifest', ['export' => $export, 'root' => $root], fn () => self::manifest__orig($export, $root)"),
        ('manifestFingerprint', 'stdClass $manifest', 'string', "'canonical.manifestFingerprint', ['manifest' => $manifest], fn () => self::manifestFingerprint__orig($manifest)"),
        ('lines', 'array $fingerprints', 'array', "'canonical.lines', ['fingerprints' => (object) $fingerprints], fn () => self::lines__orig($fingerprints)"),
        ('root', 'array $fingerprints', 'string', "'canonical.root', ['fingerprints' => (object) $fingerprints], fn () => self::root__orig($fingerprints)"),
        ('proof', 'array $fingerprints, string $id', 'array', "'canonical.proof', ['fingerprints' => (object) $fingerprints, 'id' => $id], fn () => self::proof__orig($fingerprints, $id)"),
        ('includes', 'string $root, string $line, int $index, int $size, array $proof', 'bool', "'canonical.includes', ['root' => $root, 'line' => $line, 'index' => $index, 'size' => $size, 'proof' => $proof], fn () => self::includes__orig($root, $line, $index, $size, $proof)"),
    ],
    'Csv.php': [
        ('records', 'string $path', 'array', "'csv.records', ['csv' => Log::file($path)], fn () => self::records__orig($path)"),
    ],
    'Register.php': [
        ('read', 'string $path, ?string $csv = null', 'self', "'register.read', ['json' => Log::file($path), 'csv' => $csv === null ? null : Log::file($csv), 'has_csv' => $csv !== null], fn () => self::read__orig($path, $csv)"),
    ],
    'Annex.php': [
        ('load', 'string $code', 'self', "'annex.load', ['code' => $code], fn () => self::load__orig($code)"),
    ],
    'Check.php': [
        ('run', 'Register $register, Annex $annex', 'Report', "'check.run', ['document' => $register->document, 'annex' => Log::annex($annex)], fn () => self::run__orig($register, $annex)"),
    ],
    'Statement.php': [
        ('draft', 'Report $report, ?Level $level = null, ?array $auditor = null, ?string $issuedOn = null', 'array', "'statement.draft', [...Log::inputsOf($report), 'level' => $level?->value, 'auditor' => $auditor, 'issued_on' => $issuedOn ?? date('Y-m-d')], fn () => self::draft__orig($report, $level, $auditor, $issuedOn)"),
    ],
    'Schema.php': [
        ('errors', 'mixed $document, string $schema', 'array', "'schema.errors', ['document' => $document, 'schema' => $schema], fn () => self::errors__orig($document, $schema)"),
    ],
    'Json.php': [
        ('decode', 'string $json', 'mixed', "'json.decode', ['json' => base64_encode($json)], fn () => self::decode__orig($json)"),
    ],
}

for file, wraps in WRAPS.items():
    path = src / file
    text = path.read_text()
    added = []
    for name, params, ret, call in wraps:
        text, n = re.subn(rf'public static function {name}\(', f'public static function {name}__orig(', text, count=1)
        assert n == 1, (file, name)
        added.append(f'    public static function {name}({params}): {ret}\n    {{\n        return Log::call({call});\n    }}\n')
    end = text.rstrip().rfind('}')
    text = text[:end] + '\n' + '\n'.join(added) + '}\n'
    path.write_text(text)

grader = src / 'Grader.php'
text = grader.read_text()
text = text.replace('public function grade(', 'public function grade__orig(', 1)
end = text.rstrip().rfind('}')
text = text[:end] + '''
    public function grade(array $record, ?string $part = null): Grading
    {
        $c = $this->context;

        return Log::call('grader.grade', ['context' => ['annex' => Log::annex($c->annex), 'reference_date' => $c->referenceDate, 'flows' => (object) $c->flows, 'terms' => $c->terms, 'residents' => $c->residents, 'residence_on' => $c->residenceOn, 'parts' => $c->parts, 'court_reference' => $c->courtReference], 'record' => $record, 'part' => $part], fn () => $this->grade__orig($record, $part));
    }
}
'''
grader.write_text(text)

tests = src.parent / 'tests'
pest = tests / 'Pest.php'
pest.write_text(pest.read_text() + '''
uses()->beforeEach(function () {
    Steddle\\Vcrs\\Log::$case = static::class.'::'.$this->name().' '.$this->dataName();
})->afterEach(function () {
    Steddle\\Vcrs\\Log::$case = '';
})->in(__DIR__);
''')

example = tests / 'ExampleTest.php'
text = example.read_text()
old = """    exec('php '.escapeshellarg(dirname(__DIR__).'/bin/vcrs').' '.$arguments.' 2>&1', $output, $status);
"""
assert old in text
example.write_text(text.replace(old, old + """    $files = [];
    $named = $arguments;
    $standard = realpath(standardFile(''));
    foreach (str_getcsv($arguments, ' ', "'", '') as $word) {
        $path = trim(preg_replace('/^--[a-z]+=/', '', $word), "'");
        if (is_file($path)) {
            $real = realpath($path);
            $key = str_starts_with($real, $standard) ? '{standard}'.substr($real, strlen($standard)) : '{file'.count($files).'}';
            $named = str_replace(escapeshellarg($path), $key, $named);
            $files[$key] = base64_encode(file_get_contents($path));
        }
    }
    $output = array_map(fn (string $line) => str_replace($standard, '{standard}', $line), $output);
    Steddle\\Vcrs\\Log::call('cli', ['arguments' => $named, 'files' => (object) $files], fn () => ['output' => $output, 'status' => $status]);
"""))
