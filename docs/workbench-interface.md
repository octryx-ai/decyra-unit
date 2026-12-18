# Workbench interface (`decyra-unit`)

The `decyra-unit` binary is the local core of the VS Code Unit Workbench. Every
command reads a **unit folder** — a closed calculation unit (`calc.yaml`, a
`sequence/NN-…/` folder per step, `inputs.yaml`, `outputs.yaml`, `tests.yaml`;
no `server.yaml`) — and prints **one JSON value** on stdout. A solution in the
project form is accepted too. A problem the unit has is part of that JSON; the
exit code is `0` even then, and non-zero only when the arguments themselves are
wrong. The extension follows the shapes here.

## Building and finding the binary

```
cargo build --release -p decyra-unit     # in the decyra-unit repository
```

The binary is `target/release/decyra-unit` (or `target/debug/decyra-unit` for a
debug build). The extension takes its path from a setting; a fallback search of
the workspace's `target/{release,debug}/` is reasonable.

## Example unit

A small, neutral unit ships at `crates/unit/examples/shop-risk`: a shop-risk
score from the amount, the shopper's country and a short purchase history. It has
one step of each kind — a classifier (`00-classify-country`), a filter
(`01-history-counts`), a rule set (`02-rules`) and a formula (`03-score`) — and
two saved cases. Every sample below is its real output; use it for the
extension's own tests.

## One-shot commands

`decyra-unit <command> <folder> [options]`

### `describe` — the flow and the interface

```
decyra-unit describe <folder>
```
```json
{
  "unit": { "set": "shop_score", "name": "shop-score", "title": "Shop risk score",
    "heading": "Example calculation unit \"shop-risk\": …", "description": "…",
    "version": 1, "steps": 4, "inputs": 3, "outputs": 5, "cases": 2 },
  "steps": [
    { "id": "02-rules", "kind": "rule set", "title": "Rules",
      "heading": "Step 2 - Rule set: how suspicious the purchase looks",
      "description": "Fuzzy rules read the amount, the recent-buy count and the country risk band; …",
      "file": "sequence/02-rules/model.yaml", "files": ["sequence/02-rules/model.yaml"] }
  ],
  "inputs": [ { "name": "country", "stream": "country", "type": "text" },
              { "name": "amount", "stream": "amount", "type": "number" } ],
  "outputs": [
    { "name": "risk", "type": "text" },
    { "name": "score", "type": "whole number 0-100" }
  ]
}
```
- `unit`: the header — `set`, `name` (the resource label), `title` (explicit or
  worded from the name), `heading` and `description` (from `calc.yaml`'s leading
  comment, an explicit `title:`/`description:` on the resource winning),
  `version`, and the counts `steps`/`inputs`/`outputs`/`cases`.
- `steps`: the content steps in run order, each mapped to the `sequence/NN-…`
  folder it is written in. `id` is that folder's name; `kind` is one of
  `formula step`, `classifier`, `filter`, `rule set`, `table step`; `title` is
  the worded folder name, `heading` the first line of the file's leading comment
  and `description` the lines after it (an explicit `title:`/`description:` key
  wins); `files` are the step's files (a rule step gives its step and model
  files), relative to the unit. (For a compiled solution without a readable
  `calc.yaml`, `id` falls back to the compiled node id.)
- `inputs`: the inputs from `inputs.yaml`, each with the `stream` name it maps
  from and a worded `type` ("text", "whole number 0-255", "table <layout>", …).
- `outputs`: the unit's outputs, each with a worded `type` (an output under a
  stream name takes the type of the unit name a step sets it from).

### `check` — problems and warnings

```
decyra-unit check <folder>
```
```json
{ "problems": [] }
```
Each problem is `{ "file", "line", "column", "severity", "code", "message" }`;
`severity` is `"error"` or `"warning"`. Codes include `formula` (a formula that
does not compile — error, with the file, line and column located from the entry
it names), `unknown-name` (a name a formula/condition/rule input reads that is
set nowhere in the unit — warning, with a "did you mean" when a set or declared
name is close) and `undeclared-type` (an input or output the unit gives no
type — warning). `describe`, `run`, `cases` and `what-if` return this same
`problems` list instead of their normal answer when the unit does not load.

### `cases` — the saved cases

```
decyra-unit cases <folder>
```
```json
{ "cases": [
  { "id": "low risk home country",
    "inputs": { "country": "CH", "amount": 100, "history": [[1, "settled", 50]] },
    "expected": { "shop-score": { "risk": "low", "recent_count": 1.0, "score": 0.0, "action": "allow" } } }
] }
```
`inputs` is the case's given input (where a closed unit reads its inputs);
`expected` is grouped by the resource's label.

### `run` — run one case or all

```
decyra-unit run <folder> [--case "<id>"]
```
```json
{ "results": [ {
  "case": "high everything",
  "inputs": { "country": "XX", "amount": 900, "history": [[1,"settled",10],[2,"settled",20],[3,"settled",30],[4,"settled",40]] },
  "outputs": { "risk": "high", "recent_count": 4.0, "score": 81.0, "action": "block" },
  "equal": true,
  "expected": { "shop-score": { "risk": "high", "recent_count": 4.0, "score": 81.0, "action": "block" } },
  "steps": [ { "step": "02-rules", "values": { "suspicion": 81.0 } },
             { "step": "03-score", "values": { "score": 81.0, "action": "block" } } ]
} ] }
```
- `outputs`: the unit's declared outputs for this case.
- `equal`: whether the outputs match the case's `expected`.
- `steps`: keyed by the `sequence/NN` id (as `describe` gives), each the names
  that step sets with their value. A name set in several steps shows on its last
  producer (its value is correct there). Entry-level values beside each formula
  line, and the per-rule detail of a rule step (term degrees, rules that fired),
  come with the per-step snapshot pass.

### What happened inside a step (`detail`)

A run of **one** case (`run --case`, `what-if`) also says, per step that runs a
model, what happened inside: `steps[].detail`. A run of all cases gives values
only. The detail is the run's own: every model is asked about the very input it
was called with.
- A **rule set**: `{ terms: [{ input, term, degree }], rules: [{ index, base,
  degree, result, gives: [{ output, term, degree }], weakest? }] }`. `terms` are
  the input terms the rules read, with how far each held (0 to 1). A rule's
  `index` counts through the rule bases as `model` lists them; `degree` is how
  far its condition held, `gives` what it gave each result term after its
  weight, `result` the highest of these. `weakest` — `{ input, term, not,
  degree }` — is the condition that held least, for a rule whose conditions must
  all hold and that did not hold fully.
- A **classifier**: `{ classifiers: [{ value, class, row }] }`, one per
  classifier in `model`'s order: the value read, the class given and the
  position of the row that gave it among the classifier's `rows` (null: no row
  fits, the default holds).
- A **filter**: `{ lists: { <list>: [row, …] }, filters: [{ list, looked,
  counted }] }`, one per filter in `model`'s order: the rows of every list as the
  filters saw them (a row is the list of its cells or a record, as handed in),
  how many rows the filter `looked` at and the positions of the rows that
  `counted`.

### `what-if` — a case with some inputs replaced

```
decyra-unit what-if <folder> [--case "<id>"] --input '{"amount": 900}'
```
The inputs in `--input` are laid over the case's payload (the first case when
`--case` is omitted). The answer is one `run` result; `equal` is `false`
because the inputs changed.

### Overlay — preview a change before writing

Every command takes an optional overlay (`--overlay '{"<path>": "<content>"}'`,
or `"overlay"` in a stdio request): the given files are laid over the unit
folder for that one request, so a proposed change is previewed without touching
the folder on disk. The overlay is cached by a digest of its files, and it is
the same mechanism `serve --workbench` uses for a unit sent in the request body.
An answer for overlaid files carries `"overlay": true`.
Cases address by name (`--case "<id>"`); `--case 0` does not match an index.

### `version` — what this core can do

```
decyra-unit version
```
```json
{
  "version": "0.0.1-alpha",
  "commit": null,
  "commands": [
    "describe",
    "check",
    "model",
    "edit",
    "cases",
    "run",
    "what-if",
    "functions",
    "names",
    "version",
    "reload"
  ],
  "overlay": true,
  "engine": "native",
  "packageFormat": "DCU2"
}
```
No folder is read. `commands` are the commands this core answers (one-shot and
over stdio), `overlay: true` that every command takes an overlay; `commit` is
set when the build names one. A host checks here whether the core is new enough.

### `functions` — the function catalogue

```
decyra-unit functions <folder>
```
The formula-function catalogue as JSON: `categories`, the `language` summary, and
`functions` — the platform's functions and the unit's own (from its
`functions.yaml`). Each has `name`, `signature`, `category`, `description`,
`params` (name, type, kind, default), `returns`, `blank`, `examples` (formula and
result), `origin`, `version`, and `usedBy` — the real places the unit calls it:
`{ count, places: [{ file, line }] }` (file relative to the unit, the first 20
places; absent when the unit never calls it). A unit's own function (from its
`functions.yaml`) has `origin: "unit"`, `scope` set to the unit's name, and
`definedIn` its `functions.yaml` line; a platform or project function has
`scope: null`. A project and a unit may both declare a name without clashing.

### `names` — the name index

```
decyra-unit names <folder> [--name "<name>"]
```
Without `--name`, `{ "names": [ … ] }` — every name of the unit, for search.
With `--name`, that one name's entry. Each is `{ name, type (worded), setBy, readBy }`,
where `setBy`/`readBy` are the distinct places `{ step, file, line }` (the step's
folder id, the file relative to the unit, the 1-based line; `line` is best-effort
for a name used more than once in a file). A classifier/filter/rule-set result is
set by its step in its model file (no line). Reads inside a model's own rule and
filter conditions are not indexed yet (the formulas are).

### `model` — one step as a view draws it

```
decyra-unit model <folder> --step <id>
```
The step's model without running a case; `<id>` is the step's folder name from
`describe`. Every element has a `place`: `{ file, path }` — the file relative to
the unit (the model file or the part file an element is written in) and the YAML
path inside it, for jump-to and for writing a change.
```json
{ "step": "02-rules", "kind": "rule set", "title": "Rules", "heading": "…", "description": "…",
  "files": ["sequence/02-rules/model.yaml"],
  "model": {
    "inputs": [ { "name": "amount", "reads": "amount", "range": [0, 1000], "drawn": [0, 1000],
        "terms": [ { "name": "big", "kind": "ramp", "params": [100, 500],
            "points": [[0, 0], [100, 0], [500, 1], [1000, 1]],
            "place": { "file": "sequence/02-rules/model.yaml", "path": ["inputs", "amount", "terms", "big"] } } ],
        "place": { "file": "sequence/02-rules/model.yaml", "path": ["inputs", "amount"] } },
      { "name": "risk", "reads": "risk", "range": null, "categories": ["low", "medium", "high"], "unknown": "low",
        "terms": [ { "name": "low", "kind": "oneOf", "of": ["low"], "category": true, "holds": ["low"] } ] } ],
    "outputs": [ { "name": "suspicion", "method": "weightedAverage", "range": [0, 100], "default": 0,
        "type": "int", "rounding": "round", "terms": [ { "name": "watch", "kind": "singleton", "params": [50] } ] } ],
    "ruleBases": [ { "name": "suspicion_rules", "and": "min", "or": "max", "aggregation": "max",
        "weighting": "product", "weightScale": 100,
        "rules": [ { "when": [ { "input": "amount", "term": "big", "not": false },
                               { "input": "risk", "term": "high", "not": false } ],
            "then": [ { "output": "suspicion", "term": "watch", "weight": 60, "share": 0.6 } ],
            "source": { "rule": 0 },
            "place": { "file": "sequence/02-rules/model.yaml", "path": ["ruleBases", 0, "rules", 0] } } ] } ] } }
```
- A **formula step** has no `model`; it has `entries`, in run order (the entries
  of included part files in their place): `{ name, formula, under, place }` — or
  `value` in place of `formula` where the entry is a table or a typed start
  value. `under` lists what the entry stands in, outermost first:
  `{ "if": "<condition>", "holds": true|false }` (the `then` or the `else`
  branch), `{ "each": { "for", "in" } }`, `{ "loop": {…} }`, `{ "scope": { "name" } }`.
  A step file that runs a model gives `{ block, row, rows, place }`: the model
  block and where its results go. A model step with a step file has both
  `entries` and `model`.
- A **rule set**: `inputs` (each `reads` a name of the unit, or is `fromResult`
  of an earlier rule base), with their `terms`. A term says how it is written —
  `kind` is `ramp`, `trapezoid`, `triangle`, `singleton`, `shoulderLeft`,
  `shoulderRight`, `gaussian`, `points` (with `params`), `compare` (with `op` and
  `value`), `oneOf`, `not`, `anyOf`, `allOf` (with `of`: the categories or terms
  it names), `direct` (the value itself is the degree) or `name` — and what it
  draws: `points`, the curve as `[value, degree]` over the input's `range` (a
  step is two points at one value; without a range the curve spans the terms'
  own values, given as `drawn`). The points come from the membership functions a
  run evaluates. An input with `categories` has no curve: every category is a
  term (`category: true`), and each term lists the categories it `holds` for;
  `unknown` is the category a value outside the list counts as. `outputs` are
  the results (`method`: `weightedAverage`, `centroid`, `degrees`, `list`, …; a
  `list` result has `data`: `{ columns, rows: { term: { column: value } } }`).
  `ruleBases` hold the `rules` in the order a run takes them: `when` (all must
  hold; `not: true` is "is not"), `then` (per result its term, the `weight` as
  written or null for the full weight, and `share` = weight / `weightScale`),
  `source` (`{ rule: n }`, or `{ table: t, row: r }` for a row of a rule table).
  A rule written as text with OR or NOT has `condition` (a tree of `all` / `any`
  / `not`) in place of `when`, and its `text`.
- A **classifier**: `model.classifiers`, each `{ name, reads, readsResultOf,
  target, categories, default, precedence, numericRanges, table, rows, place }`;
  `rows` are `{ to, values, ignoreCase, wildcards }` with short forms and shared
  tables resolved as a run resolves them. With a shared `table`, `rowsPlace` is
  where that table is written. A row has its own `place` where its values stand
  in one spot (`class: values` of a map, or the `values` of a list item; not a
  `lookup`, which has one key per value); `defaultPlace` is where the
  classifier's own `default` is written.
- A **filter**: `model.lists` (`{ name, columns }`) and `model.filters`, each
  `{ list, index, where, when, scan, count, outputs, source, place }`: `where` is
  the condition as written, `when` the same as groups of single conditions (a row
  counts when every condition of one group holds; each `{ column, op, value |
  field, pre, of, compare, … }`), `scan` and `count` which rows are looked at
  (`count` 0: every row). An output is `{ name, written, function, op, column,
  type, clamp, default, … }`: `written` is the function as the model writes it
  (`COUNT()`), the rest how the value is stored.
- Errors: `{ "error": "…", "code": "unknown-step" | "usage" | "no-source" | "model" }`.
- With an overlay the answer is the model of the proposed files.

### `edit` — what to write for a change

```
decyra-unit edit <folder> --step <id> --op '<json>'
```
A change someone asks for in a view, turned into what has to be written — the
file, the YAML path and the value in the form that file is written in. The core
writes nothing: a host splices the value in, tries the result as an overlay
(`check`, `run`) and writes it only when a person says so.
```json
{ "edits": [ { "file": "sequence/02-rules/model.yaml", "action": "append",
               "path": ["ruleBases", 0, "rules"],
               "value": { "if": { "amount": "big", "risk": "!medium" }, "then": { "suspicion": ["watch", 30] } } } ],
  "words": { "what": "rule.add", "base": "suspicion_rules" } }
```
- `action`: `append` (`value` is a new item at the end of the list at `path`),
  `replace` (`value` takes the place of what stands at `path`), `set` (`value`
  under the key `key` of the map at `path`), `remove` (the item or entry at
  `path` goes), `create` (a new file `file` with the content `value`). Several
  edits apply in order. A `set` may carry
  `block`: the maps of `value` (their paths inside it; `[]` is the value itself)
  that are written line by line — a new input and its `terms` — while everything
  else stands on its key's line.
- Operations on a **rule set** (`op.kind`):
  - `rule.add` — `{ base, when: [{ input, term, not? }], then: [{ output, term,
    weight? }] }`: a new rule in the rule base `base`. `weight` is as the rule
    base writes weights (with `weightScale: 100`, 30 is 30 %); left out, the
    rule gives the term fully. It is written as a row of the first rule table
    of the base whose columns hold all of its inputs and results (`*` for an
    input it does not ask), else as an `if` / `then` rule at the end of `rules`.
  - `rule.change` — `{ index, when, then }`: the rule with the number `index`
    (as `model` counts rules through the rule bases) becomes this rule, where
    it stands; a table row that no longer fits its table goes and the rule is
    written as `if` / `then`.
  - `rule.remove` — `{ index }`.
  - `term.add` — `{ input, name, shape }`, `term.change` — `{ input, term,
    shape }`, `term.remove` — `{ input, term }`: a term of an input. `shape` is
    `{ kind, params }` for `ramp` (2 values; falling when the first is the
    larger), `triangle` (3), `trapezoid` (4), `singleton` (1), `shoulderLeft`,
    `shoulderRight`, `gaussian` (2) and `points` (`params`: `[[value, degree],
    …]`); `{ kind: "compare", op, value }` (`>`, `>=`, `<`, `<=`, `=`);
    `{ kind, of: [names] }` for `not` (one term), `oneOf` (classes), `anyOf`,
    `allOf` (terms); `{ kind: "direct" }` (the value itself is the degree). It
    is written in the short form the input files use — `{ramp: [85, 95]}`,
    `x > 250`, `not other`, `[high, veryHigh]`, `{points: {5: 1, 30: 0.8}}` —
    where the input's terms stand: its own `terms` map, or the shared file its
    `terms: {include: …}` names; an input without terms gets `terms` with the
    first one. A term a rule asks for, or another term is built on, is not
    removed; a class of the input is a term without being written and cannot
    be changed.
  - `input.add` — `{ name, reads?, range | categories, unknown?, terms: [{ name,
    shape }] }`: a new input with a range `[lowest, highest]` or a list of
    classes (`unknown`: the class a value outside the list counts as), `reads`
    when it reads another name of the unit. It is written into the rule set's
    `inputs` map, or into the last file its `inputs: {include: …}` names.
    `input.remove` — `{ input }`, refused while a rule asks about it.
  - `result.term.add` — `{ output, term, data? | shape? }`: a new term of a
    result. For a result that lists the rules that fired (`data`), the term is
    a new rule name: a row of `data.rows` with one cell per column, taken from
    `data` by column name (a column left out is empty). For a result with a
    plain list of terms it is a new item of the list; for a result whose terms
    have shapes it needs a `shape` (as a term of an input).
    `result.term.remove` — `{ output, term }`, refused while a rule gives it.
  - `base.add` — `{ name }`: a new rule base with the settings of the last one
    (`and`, `or`, `aggregation`, `weightScale`, `weighting`) and no rules: a
    new item of the model's `ruleBases` list, or — where the rule bases are
    part files (`ruleBases: {include: […]}`) — a new part file
    `rule-base-<name>.yaml` (`action: "create"`, `value`: the file's content)
    and its name appended to the list of files.
- What cannot be written is `{ "error": "<a sentence for a person>", "code":
  "edit" }`: an input, result or term the rule set does not have ("add the term
  first"), a rule without a result, a rule number that does not exist, a shape
  with the wrong number of values, an operation that is no change of this kind
  of step.

## Long-lived mode (fast what-if)

```
decyra-unit workbench --stdio <folder>
```
One JSON request per line on stdin, one JSON answer per line on stdout; the unit
stays loaded, so a what-if answers in milliseconds.
```json
{ "cmd": "run", "case": "low risk home country" }
{ "cmd": "what-if", "case": "low risk home country", "inputs": { "country": "XX" } }
{ "cmd": "model", "step": "02-rules" }
{ "cmd": "reload" }
```
`cmd` is the command name; `case` and `inputs` are the options. `reload` reloads
the folder (after a file change) and answers `{ "reloaded": true }`.

## The service (`serve --workbench`)

```
decyra-unit serve --workbench [--listen 127.0.0.1:8147] [--root <dir>] [--token-file <file>] [--max-body <bytes>]
```
The same commands over HTTP, for a host that cannot start the binary beside the
unit (a web application's backend). The service needs a token of at least 16
characters, from `--token-file` or the environment variable
`DECYRA_UNIT_TOKEN`; it does not start without one. It speaks plain HTTP: put
it behind the host's own TLS, on a private network.

`POST /workbench` with `Authorization: Bearer <token>`:
```json
{ "id": "r1", "command": "run", "case": "low risk home country",
  "unit": { "files": { "calc.yaml": "…", "sequence/03-score/step.yaml": "…" } },
  "overlay": { "sequence/03-score/step.yaml": "…proposed…" } }
```
- `command` and its options are those of the stdio mode (`reload` is not one:
  the service loads what a request names).
- `unit` is the unit to answer for: `{ "files": { path: text } }` — every file of
  the unit folder, paths relative to it — or `{ "folder": "<name>" }`, a folder
  under `--root` (a folder outside the root, or without a `calc.yaml`, is not
  found). `overlay` lays proposed files over either.
- The answer is the command's answer with `id` echoed. A unit stays loaded
  between requests (a few units, by their content), so a second question on the
  same files is answered in milliseconds; a named folder is read again when a
  file in it changed.

| Status | When |
|---|---|
| 200 | answered — also `check` with problems |
| 400 | the request is no JSON object, has no unit, names an unknown command, a file path leaves the unit, or the command answers an error (`{ "error", "code" }`) |
| 401 | no token or a wrong one |
| 404 | an unknown folder; any other path |
| 413 | the body is larger than `--max-body` (8 MiB unless set) |
| 422 | the unit does not load: the answer is `{ "problems": […] }` |

`GET /health` needs no token: `{ "status": "ok", "version", "commit",
"catalogue" }` — `catalogue` is a digest of the platform's function catalogue
(two services with the same digest know the same functions).

## Still to come (later passes of W1)

`g` explain (why a result, as JSON / Markdown / HTML).

### Local compilation comparison

`decyra-unit compare-local <original> <rebuilt>` compiles both units in memory and returns aggregate counts. Check `equal` even when the command exits successfully. The comparison checks the selected set, pipeline, step and interface. It requires byte-identical program and pipeline documents. Other YAML resources may differ in formatting when the strict loader returns the same ordered, typed content. A missing or additional file fails the comparison. Run the case suite separately to check saved tests.
