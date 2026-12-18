## Formeln schreiben

Die [Beispielregel](../crates/calc/examples/readable.yaml) wird vom YAML-Lader und
vom Rechenkern getestet. Die neue Schreibweise ist an CEL angelehnt und lässt
sich mit den bisherigen Formeln mischen. Bestehende Regeln können so bleiben.
Zahlen, Leerwerte und Vergleiche folgen weiterhin den Einstellungen des Formelsatzes.

| Bisher | Zusätzlich möglich |
| --- | --- |
| `AND(a, OR(b, NOT(c)))` | `a and (b or not c)` |
| `a = b`, `a <> b` | `a == b`, `a != b` |
| `MOD(n, 5)` | `n % 5` |
| `IF(a, x, y)` | `if a then x else y` |
| `CONTAINS(text, part)` | `part in text` oder `text.contains(part)` |
| `IN(x, a, b)` | `x in LIST(a, b)` |
| `STARTS_WITH(TRIM(s), "A")` | `s.trim().startsWith("A")` |
| `COUNT(FILTER(xs, LAMBDA(x, x > 5)))` | `xs.filter(x, x > 5).count()` |

`%` hat die Priorität von Multiplikation und Division. Vergleiche und `in`
binden stärker als vorangestelltes `not`, danach folgen `and` und `or`.
`NOT(...)` bleibt ein normaler Funktionsaufruf. Bei gemischten Bedingungen
helfen Klammern. Namen nach einem Punkt sind Felder, bis ein Aufruf folgt.

`xs.map(x, x.amount)` bildet eine Liste ab. `xs.exists(x, x.active)` bricht
beim ersten Treffer ab, `xs.all(x, x.active)` beim ersten Gegenbeispiel.
Bei einer leeren Liste ergibt das FALSE beziehungsweise TRUE. Die Bindung des
Laufnamens gilt nur im Ausdruck. Text unterstützt auch `.endsWith(text)` und
`.split(separator)`. Freie Methodenaufrufe auf dem Host sind nicht vorgesehen.

In der Listenform darf eine Zuweisung als `name` und `value` geschrieben werden.
Bei `name`, `when` und `then` bezeichnet der Name die Regel und erzeugt keinen
Ausgabewert. Die Aktionen in `then` und `else` sind geordnete Listen.
Zum Erhöhen eines Werts immer `score: score + 25` schreiben. YAML kann
`+25` bereits beim Einlesen als die Zahl 25 behandeln.

Bei `cases` zählt die erste erfüllte Bedingung. Ein abschließendes `otherwise`
ist Pflicht. Optional begrenzt `max` das Ergebnis nach oben. Zeichenketten
in den Ergebnisfeldern sind Formeln, für Text daher z. B. `then: '"review"'`.
Die frühere Form mit `IFS` und `MIN` bleibt gültig.

Vor dem Einsatz neuer Ausdrücke Prozessor und Unit gemeinsam neu bauen.
Alte Programme können die neue Syntax nicht auswerten.

### Bedingungen, Diagnose und Laufzeit

`if (a or b) and c then 1 else 0` und `if -x > 0 then 1 else 0`
lassen sich direkt schreiben. Der Formatierer kann lange Ausdrücke an
`and`, `or`, `then` und `else` umbrechen. Er prüft dafür die Tokenfolge.

Für eine einzelne Diagnose liefert `calc.explain(&step, &files, &event, "score")`
das Ergebnis und eine geordnete Liste von `RuleChange { name, before, after }`.
Die Diagnose erfasst die ausgeführten `then`-Zweige benannter Regeln auf
oberster Ebene eines geordneten Sets. Die Bedingung läuft je Regel einmal.
Die Methode instrumentiert eine Kopie vor der Übersetzung. Ein `stopIf`
innerhalb der beobachteten Verzweigung wird abgelehnt. Die normale Ausführung
hat keine zusätzlichen Ausgabefelder. Die Diagnose gibt Werte an den Aufrufer
zurück und schreibt kein Protokoll.

`cargo run --release --locked -p decyra-calc --example compare_readable`
misst die Auswertung zweier vorab übersetzter synthetischer Formeln. Die
Reihenfolge wechselt je Runde. Die Messung umfasst weder das Laden eines
Servers noch Datenbankzugriffe.
