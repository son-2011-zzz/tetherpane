"""Validate Android source layout and CI metadata without a JDK or Android SDK."""

import re
import sys
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[3]
ANDROID = ROOT / "apps" / "android"
APP = ANDROID / "app"
CI = ROOT / ".github"
PACKAGE = "dev.tetherpane.client"
ANDROID_NS = "{http://schemas.android.com/apk/res/android}"
LEGACY = re.compile("|".join(("stage" + "desk", "hey" + r"\s*" + "d" + "ani", r"\bd" + r"ani\b")), re.I)
NAME = r"[A-Za-z_]\w*"
QUALIFIED = rf"{NAME}(?:\.{NAME})*"
DECLARATION_OR_DELIMITER = re.compile(
    rf"\b(?:class|interface|object|typealias|val|var|fun(?!\s+interface\b))\s+({NAME})\b|[(){{}}\[\]]"
)
TOKEN = re.compile(r"//|/\*|\"\"\"|\"|'|\x60|[(){}\[\]]")
BLOCK_COMMENT = re.compile(r"/\*|\*/")


def kotlin_code(source):
    """Mask literals and comments while checking delimiters, including string templates."""
    projection = list(source)
    cursor = 0

    def fail(message):
        line = source.count("\n", 0, cursor) + 1
        raise ValueError(f"line {line}, {message}")

    def mask(start, end):
        projection[start:end] = ["\n" if char == "\n" else " " for char in source[start:end]]

    def literal(delimiter):
        nonlocal cursor
        while cursor < len(source):
            if source.startswith(delimiter, cursor):
                cursor += len(delimiter)
                return
            if delimiter in ('"', '"""') and source.startswith("$" + "{", cursor):
                cursor += 2
                code("}")
            elif delimiter in ('"', "'") and source[cursor] == "\\":
                cursor += 2
            elif delimiter != '"""' and source[cursor] == "\n":
                fail("unterminated literal")
            else:
                cursor += 1
        fail("unterminated literal")

    def code(expected=None):
        nonlocal cursor
        while match := TOKEN.search(source, cursor):
            start, cursor = match.span()
            token = match.group()
            if token == "//":
                cursor = source.find("\n", cursor)
                if cursor == -1:
                    cursor = len(source)
                mask(start, cursor)
            elif token == "/*":
                depth = 1
                while depth:
                    match = BLOCK_COMMENT.search(source, cursor)
                    if match is None:
                        fail("unterminated block comment")
                    cursor = match.end()
                    depth += 1 if match.group() == "/*" else -1
                mask(start, cursor)
            elif token in ('"', '"""', "'", "\x60"):
                literal(token)
                mask(start, cursor)
            elif token in "({[":
                code({"(": ")", "{": "}", "[": "]"}[token])
            elif token == expected:
                return
            else:
                fail(f"unexpected delimiter {token!r}")
        if expected:
            fail(f"missing delimiter {expected!r}")

    code()
    return "".join(projection)


def top_level_symbols(code):
    depth = 0
    for match in DECLARATION_OR_DELIMITER.finditer(code):
        if name := match[1]:
            if depth == 0:
                yield name
        else:
            depth += 1 if match[0] in "({[" else -1


def main():
    errors = []

    def require(condition, path, message):
        if not condition:
            errors.append(f"{path.relative_to(ROOT)}: {message}")

    source_roots = [APP / "src" / mode / "java" for mode in ("main", "test")]
    kotlin = {}
    declarations = {f"{PACKAGE}.R", f"{PACKAGE}.BuildConfig"}
    branded_symbols = set()
    for source_root in source_roots:
        files = sorted(source_root.rglob("*.kt"))
        require(bool(files), source_root, "no Kotlin sources")
        for path in files:
            try:
                code = kotlin_code(path.read_text(encoding="utf-8"))
            except ValueError as error:
                require(False, path, error)
                continue
            package = ".".join(path.relative_to(source_root).parts[:-1])
            actual = re.findall(rf"(?m)^\s*package\s+({QUALIFIED})\s*$", code)
            require(actual == [package], path, f"expected one package declaration matching {package}")
            require(package == PACKAGE or package.startswith(f"{PACKAGE}."), path, "unexpected source root package")
            names = set(top_level_symbols(code))
            declarations.update(f"{package}.{name}" for name in names)
            branded_symbols.update(name for name in names if name.startswith("TetherPane"))
            if path.stem.startswith("TetherPane"):
                require(path.stem in names, path, "filename does not match its branded declaration")
            kotlin[path] = code

    for path, code in kotlin.items():
        imports = re.findall(rf"(?m)^\s*import\s+({QUALIFIED}(?:\.\*)?)(?:\s+as\s+{NAME})?\s*$", code)
        for name in imports:
            if name.startswith("dev."):
                require(name in declarations, path, f"unresolved project import {name}")
        for name in set(re.findall(r"\bTetherPane[A-Z]\w*", code)):
            require(name in branded_symbols, path, f"unresolved renamed symbol {name}")

    resources = set()
    xml = {}
    for path in sorted(path for root in (ANDROID, CI) for path in root.rglob("*.xml")):
        try:
            root = ElementTree.parse(path).getroot()
        except ElementTree.ParseError as error:
            require(False, path, error)
            continue
        xml[path] = root
        if path.is_relative_to(APP / "src" / "main" / "res"):
            kind = path.parent.name.split("-")[0]
            if kind == "values":
                resources.update(f"{item.tag}/{item.attrib['name']}" for item in root if "name" in item.attrib)
            else:
                resources.add(f"{kind}/{path.stem}")

    for path, root in xml.items():
        for item in root.iter():
            for value in [*item.attrib.values(), item.text or ""]:
                match = re.fullmatch(rf"@({NAME}/{QUALIFIED})", value.strip())
                if match:
                    require(match[1] in resources, path, f"unresolved Android resource {value}")

    for path, code in kotlin.items():
        for kind, name in set(re.findall(rf"\bR\.({NAME})\.({NAME})\b", code)):
            require(f"{kind}/{name}" in resources, path, f"unresolved generated resource R.{kind}.{name}")

    manifest = APP / "src" / "main" / "AndroidManifest.xml"
    require(manifest.is_file(), manifest, "missing Android manifest")
    if manifest in xml:
        root = xml[manifest]
        require(root.tag == "manifest" and root.get("package", PACKAGE) == PACKAGE, manifest, "invalid manifest namespace")
        activities = root.findall("./application/activity")
        expected = f"{PACKAGE}.MainActivity"
        require(any(activity.get(f"{ANDROID_NS}name") == expected for activity in activities), manifest, "launcher activity mismatch")
        for activity in activities:
            name = activity.get(f"{ANDROID_NS}name", "")
            require(name in declarations, manifest, f"unresolved activity {name}")

    strings = APP / "src" / "main" / "res" / "values" / "strings.xml"
    if strings in xml:
        app_name = xml[strings].findtext("./string[@name='app_name']")
        require(app_name == "TetherPane", strings, "incorrect launcher app label")
    vietnamese = strings.parent.with_name("values-vi") / strings.name
    require(vietnamese.is_file(), vietnamese, "missing Vietnamese strings")
    if strings in xml and vietnamese in xml:
        default_keys = {item.get("name") for item in xml[strings].findall("string")}
        localized_keys = {item.get("name") for item in xml[vietnamese].findall("string")}
        for key in sorted(default_keys - localized_keys):
            require(False, vietnamese, f"missing Vietnamese translation for {key}")
        for key in sorted(localized_keys - default_keys):
            require(False, vietnamese, f"missing default string for {key}")
        require(
            xml[vietnamese].findtext("./string[@name='app_name']") == "TetherPane",
            vietnamese,
            "incorrect Vietnamese launcher app label",
        )

    gradle = APP / "build.gradle.kts"
    for path in sorted(ANDROID.rglob("*.gradle.kts")):
        try:
            kotlin_code(path.read_text(encoding="utf-8"))
        except ValueError as error:
            require(False, path, error)
    gradle_text = gradle.read_text(encoding="utf-8")
    for key in ("namespace", "applicationId"):
        values = re.findall(rf'(?m)^\s*{key}\s*=\s*"([^"]+)"', gradle_text)
        require(values == [PACKAGE], gradle, f"{key} must equal {PACKAGE}")
    settings = ANDROID / "settings.gradle.kts"
    require('rootProject.name = "TetherPaneAndroid"' in settings.read_text(encoding="utf-8"), settings, "incorrect Gradle project name")

    workflow = CI / "workflows" / "android-apk.yml"
    workflow_text = workflow.read_text(encoding="utf-8")
    for line in (
        "name: TetherPane Android CI & Debug APK",
        "working-directory: apps/android",
        "run: python scripts/validate_structure.py",
        "run: ./gradlew testDebugUnitTest assembleDebug --stacktrace",
        "name: tetherpane-android-debug-apk",
        "name: tetherpane-android-unit-test-reports",
        "path: apps/android/app/build/outputs/apk/debug/app-debug.apk",
    ):
        require(line in workflow_text, workflow, f"missing {line!r}")

    for root in (ANDROID, CI):
        for path in root.rglob("*"):
            if not path.is_file() or {"build", ".gradle", "__pycache__"}.intersection(path.relative_to(root).parts):
                continue
            require(not LEGACY.search(path.relative_to(root).as_posix()), path, "legacy branding in path")
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            match = LEGACY.search(text)
            if match:
                line = text.count("\n", 0, match.start()) + 1
                require(False, path, f"legacy branding on line {line}")

    for error in errors:
        print(error, file=sys.stderr)
    print(f"Validated {len(kotlin)} Kotlin sources, {len(xml)} XML files, Gradle, and Android CI with {len(errors)} errors.")
    return bool(errors)


if __name__ == "__main__":
    sys.exit(main())
