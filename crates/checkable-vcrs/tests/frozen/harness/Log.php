<?php

namespace Steddle\Vcrs;

use Steddle\Seal\Refused;
use Throwable;
use WeakMap;

/**
 * Harness only, in a scratch copy: writes each top-level call a test makes, its input and its output or exception,
 * to one JSON file per test case under VCRS_FROZEN.
 */
final class Log
{
    public static string $case = '';

    private static int $depth = 0;

    private static ?WeakMap $reports = null;

    public static function call(string $name, array $in, callable $fn): mixed
    {
        if (self::$depth > 0 || self::$case === '' || getenv('VCRS_FROZEN') === false) {
            return $fn();
        }

        self::$depth++;
        $entry = ['call' => $name, 'in' => $in];

        try {
            $out = $fn();
            $entry['out'] = self::view($out);

            if ($out instanceof Report) {
                self::$reports ??= new WeakMap;
                self::$reports[$out] = ['document' => $in['document'], 'annex' => $in['annex']];
            }

            return $out;
        } catch (Throwable $e) {
            $entry['throws'] = [
                'class' => (new \ReflectionClass($e))->getShortName(),
                'message' => $e->getMessage(),
                'errors' => $e instanceof InvalidRegister ? $e->errors : null,
                'why' => $e instanceof Refused ? $e->why : null,
            ];

            throw $e;
        } finally {
            self::$depth--;
            self::write($entry);
        }
    }

    public static function inputsOf(Report $report): array
    {
        return self::$reports[$report] ?? ['document' => null, 'annex' => null];
    }

    public static function file(?string $path): ?string
    {
        return $path !== null && is_file($path) ? base64_encode(file_get_contents($path)) : null;
    }

    public static function annex(Annex $annex): array
    {
        return get_object_vars($annex);
    }

    public static function view(mixed $out): mixed
    {
        return match (true) {
            $out instanceof Report => [
                'array' => $out->toArray(),
                'blocking' => array_map(fn (array $f): array => [...$f, 'code' => $f['code']->value], $out->blocking()),
                'group_coverage' => $out->groupCoverage(),
                'part_gradings' => array_map(fn (array $parts) => array_map(fn (Grading $g) => ['grade' => $g->grade->value, 'reasons' => $g->reasonCodes()], $parts), $out->partGradings),
                'fingerprints' => $out->fingerprints,
                'manifest' => $out->manifest,
                'lines' => Canonical::lines($out->fingerprints),
                'level' => $out->level()?->value,
            ],
            $out instanceof Register => ['document' => $out->document],
            $out instanceof Annex => self::annex($out),
            $out instanceof Grading => ['grade' => $out->grade->value, 'reasons' => $out->reasonCodes()],
            default => $out,
        };
    }

    private static function finite(mixed $value): mixed
    {
        return match (true) {
            is_float($value) && ! is_finite($value) => ['$nonfinite' => is_nan($value) ? 'NaN' : ($value > 0 ? 'INF' : '-INF')],
            is_array($value) => array_map(self::finite(...), $value),
            $value instanceof \stdClass => (object) array_map(self::finite(...), get_object_vars($value)),
            default => $value,
        };
    }

    private static function write(array $entry): void
    {
        $dir = getenv('VCRS_FROZEN');
        $name = preg_replace('/[^A-Za-z0-9._-]+/', '_', self::$case);
        $name = strlen($name) > 180 ? substr($name, 0, 140).'-'.substr(md5(self::$case), 0, 12) : $name;
        $path = "{$dir}/{$name}.jsonl";

        file_put_contents($path, json_encode(self::finite(['case' => self::$case] + $entry), JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION | JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE)."\n", FILE_APPEND);
    }
}
