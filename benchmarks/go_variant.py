"""Prepare isolated Go compiler variants for performance comparisons.

Only benchmark copies are changed. This deliberately removes XML generation,
not merely its destination writer, including XML-only identifier metadata work.
"""
from pathlib import Path
import re
import shutil


def function_span(source, name):
    pattern = r"(?ms)^func (?:\(c \*CompilationEngine\) )?" + re.escape(name) + r"\([^\n]*\).*?^}\n?"
    match = re.search(pattern, source)
    if match is None:
        raise RuntimeError("Go source layout changed: missing function " + name)
    return match.span()


def replace_function(source, name, replacement=""):
    start, end = function_span(source, name)
    return source[:start] + replacement + source[end:]


def remove_xml(source):
    # The upstream Go package may already have the VM-only implementation.
    if 'xml.' not in source and 'c.encoder' not in source:
        return source
    source = source.replace('\t"encoding/xml"\n', '', 1)
    source, count = re.subn(r"(?m)^\tencoder\s+\*xml\.Encoder\n", "", source)
    if count != 1:
        raise RuntimeError("expected one encoder field")
    start = source.index('type Usage int\n')
    end = source.index('func NewCompilationEngine(', start)
    source = source[:start] + source[end:]
    source = source.replace('\tencoder := xml.NewEncoder(io.Discard)\n', '', 1)
    source = source.replace('\tencoder.Indent("", "  ")\n', '', 1)
    source = source.replace('encoder: encoder, ', '', 1)
    for name in ['writeValue', 'startTag', 'endTag', 'writeIdentifierWithSymbol', 'eatIdentifierWithSymbol']:
        source = replace_function(source, name)
    source = replace_function(source, 'eatIdentifierUse',
        'func (c *CompilationEngine) eatIdentifierUse() {\n\tc.eatIdentifier()\n}\n')
    source = re.sub(r'(?m)^(\s*)c\.eatIdentifierWithSymbol\([^\n]*\)$', r'\1c.eatIdentifier()', source)
    lines = source.splitlines(keepends=True)
    cleaned = []
    position = 0
    while position < len(lines):
        line = lines[position]
        if ('if err := c.encoder.' in line or
            re.search(r'\b(?:root|tag) := xml\.StartElement\{', line)):
            balance = line.count('{') - line.count('}')
            position += 1
            while balance:
                if position >= len(lines):
                    raise RuntimeError('unbalanced XML block')
                balance += lines[position].count('{') - lines[position].count('}')
                position += 1
            continue
        if ('c.writeValue(' in line or 'c.endTag(' in line or ' := c.startTag(' in line):
            position += 1
            continue
        cleaned.append(line)
        position += 1
    source = ''.join(cleaned)
    if re.search(r'\bxml\.|c\.encoder|NewCategory\(|NewIndexLessCategory\(|\bCategory\b', source):
        raise RuntimeError('XML or metadata references remain')
    return source


def prepare_go(go_root, destination, buffered=False):
    shutil.copytree(go_root, destination, ignore=shutil.ignore_patterns('.git', '*_test.go'))
    engine = destination / 'compilation_engine/compilation_engine.go'
    engine.write_text(remove_xml(engine.read_text()))
    main = destination / 'main.go'
    source = main.read_text()
    has_buffer = 'buffer := bufio.NewWriterSize(output, 8192)' in source
    if buffered and not has_buffer:
        source = source.replace('import (\n', 'import (\n\t"bufio"\n', 1)
        source = source.replace(
            'engine := compilation_engine.NewCompilationEngine(output, *tokenizer)',
            'buffer := bufio.NewWriterSize(output, 8192)\n\tengine := compilation_engine.NewCompilationEngine(buffer, *tokenizer)', 1)
        source = source.replace('return output.Close()',
            'if err := buffer.Flush(); err != nil {\n\t\treturn err\n\t}\n\treturn output.Close()', 1)
    elif not buffered and has_buffer:
        source = source.replace('\t"bufio"\n', '', 1)
        source = source.replace('\tbuffer := bufio.NewWriterSize(output, 8192)\n', '', 1)
        source = source.replace('NewCompilationEngine(buffer, *tokenizer)', 'NewCompilationEngine(output, *tokenizer)', 1)
        source = source.replace('\tif err := buffer.Flush(); err != nil {\n\t\treturn err\n\t}\n', '', 1)
    main.write_text(source)
    return destination
