#!/usr/bin/env python3
"""Smoke test of tools/cmlu-authentication-apply and tools/cmlu-oidc-directory-apply: both need STALWART_URL (no default) and read it at load time. Run: python3 -I tests/directory-apply.test.py"""
import importlib.machinery
import importlib.util
import io
import os
import sys
from contextlib import redirect_stdout

sys.dont_write_bytecode = True
here = os.path.dirname(os.path.abspath(__file__))
fails = 0


def load(tool):
    path = os.path.join(here, "..", "tools", tool)
    spec = importlib.util.spec_from_loader(tool, importlib.machinery.SourceFileLoader(tool, path))
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def check(what, ok, detail=""):
    global fails
    print(("ok    " if ok else "FAIL  ") + what)
    if not ok:
        fails += 1
        print("      " + str(detail))


def run(m):
    buf = io.StringIO()
    with redirect_stdout(buf):
        try:
            m.main()
        except SystemExit as e:
            return buf.getvalue(), e.code
    return buf.getvalue(), None


def done():
    if fails:
        print(f"{fails} self-test(s) failed", file=sys.stderr)
        sys.exit(1)
    print("all self-tests passed")

for tool in ("cmlu-authentication-apply", "cmlu-oidc-directory-apply"):
    os.environ.pop("STALWART_URL", None)
    try:
        load(tool)
        check(tool + ": a missing STALWART_URL stops the load", False)
    except KeyError as e:
        check(tool + ": a missing STALWART_URL stops the load", e.args == ("STALWART_URL",), e)
    os.environ["STALWART_URL"] = "https://stalwart.example.invalid:8443"
    check(tool + ": loads with the variable", load(tool).BASE == "https://stalwart.example.invalid:8443")
done()
