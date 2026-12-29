#!/usr/bin/env python3
"""Self-test of cmlu-identities-apply against a mock of Stalwart's JMAP answers (invented accounts at example.invalid). Run:
python3 -I tests/identities-apply.test.py
Proves: team and member identities of a team address are renamed to the default and only `name` is sent; a personal address is untouched; an alias of a team is a
team address; receive-only and wildcard identities are skipped; `names` overrides the default and can name a personal address; a second run sends nothing; a dry run
sends nothing but names the changes; a refused update is a problem that does not stop the others; address, signature, reply-to and bcc survive.
With the generated signature file: every listed address (team addresses, aliases, a member's own identity for them, a person's own addresses) gets its text and\nhtml with the identity's name, nothing else is touched, a second run sends nothing."""
import importlib.machinery
import importlib.util
import os
import sys

sys.dont_write_bytecode = True
here = os.path.dirname(os.path.abspath(__file__))
os.environ.setdefault("STALWART_URL", "https://stalwart.example.invalid:8443")
path = os.path.join(here, "..", "tools", "cmlu-identities-apply")
spec = importlib.util.spec_from_loader("identities_apply", importlib.machinery.SourceFileLoader("identities_apply", path))
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

fails = 0


def check(what, ok, detail=""):
    global fails
    print(("ok    " if ok else "FAIL  ") + what)
    if not ok:
        fails += 1
        print("      " + str(detail))


def ident(i, name, email, **kw):
    return {"id": i, "name": name, "email": email, "textSignature": "sig", "replyTo": None, "bcc": None, **kw}


class Server:
    def __init__(self, refuse=()):
        self.domains = [{"id": "d1", "name": "example.invalid"}]
        self.accounts = [
            {"id": "g1", "@type": "Group", "name": "fin", "domainId": "d1", "aliases": {"0": {"name": "tax", "domainId": "d1", "enable": True}}},
            {"id": "g2", "@type": "Group", "name": "catchall", "domainId": "d1", "aliases": {}},
            {"id": "u1", "@type": "User", "name": "robin", "domainId": "d1", "aliases": {}},
            {"id": "u2", "@type": "User", "name": "owner", "domainId": "d1", "aliases": {"0": {"name": "boss", "domainId": "d1", "enable": True}}},
        ]
        self.ids = {
            "g1": [ident("a", "fin@example.invalid", "fin@example.invalid"), ident("b", "fin@example.invalid", "tax@example.invalid", bcc=[{"email": "x@example.invalid"}])],
            "g2": [ident("a", "catchall@example.invalid", "catchall@example.invalid")],
            "u1": [ident("a", "Robin", "robin@example.invalid"), ident("b", "Robin", "fin@example.invalid"), ident("c", "Robin", "tax@example.invalid"), ident("d", "Robin", "*@example.invalid")],
            "u2": [ident("a", "Owner", "owner@example.invalid"), ident("b", "Owner", "boss@example.invalid"), ident("c", "Owner", "catchall@example.invalid")],
        }
        self.sets = []
        self.refuse = set(refuse)
        self.keep = set()

    def __call__(self, method, args):
        if method == "x:Domain/get":
            return {"list": self.domains}
        if method == "x:Account/get":
            return {"list": self.accounts}
        if method == "Identity/get":
            return {"list": [dict(i) for i in self.ids[args["accountId"]]]}
        if method == "Identity/set":
            self.sets.append(args)
            if args["accountId"] in self.refuse:
                return {"notUpdated": {k: {"type": "forbidden"} for k in args["update"]}}
            for k, patch in args["update"].items():
                next(i for i in self.ids[args["accountId"]] if i["id"] == k).update(patch)
            gone = args.get("destroy") or []
            if args["accountId"] in self.keep:
                return {"updated": {k: None for k in args["update"]}, "notDestroyed": {k: {"type": "forbidden"} for k in gone}}
            self.ids[args["accountId"]] = [i for i in self.ids[args["accountId"]] if i["id"] not in gone]
            return {"updated": {k: None for k in args["update"]}, "destroyed": gone}
        raise AssertionError(method)


CFG = {"default": "Sender Name", "receive_only": ["catchall@example.invalid"], "names": {}}


def go(s, cfg=CFG, dry=False):
    lines = []
    n = m.run(s, cfg, dry, lines.append)
    return n, "\n".join(lines)


def name_of(s, acct, i):
    return next(x for x in s.ids[acct] if x["id"] == i)["name"]


s = Server()
n, out = go(s)
check("team identities renamed", name_of(s, "g1", "a") == "Sender Name" and name_of(s, "g1", "b") == "Sender Name", out)
check("member identities of team addresses renamed (address and alias)", name_of(s, "u1", "b") == "Sender Name" and name_of(s, "u1", "c") == "Sender Name", out)
check("personal addresses untouched", name_of(s, "u1", "a") == "Robin" and name_of(s, "u2", "a") == "Owner" and name_of(s, "u2", "b") == "Owner", out)
check("receive-only and wildcard skipped", name_of(s, "g2", "a") == "catchall@example.invalid" and name_of(s, "u2", "c") == "Owner" and name_of(s, "u1", "d") == "Robin", out)
check("only name is sent", all(set(p) <= {"name"} for a in s.sets for p in a["update"].values()), s.sets)
check("signature and bcc survive", next(i for i in s.ids["g1"] if i["id"] == "b")["bcc"] and s.ids["g1"][0]["textSignature"] == "sig", s.ids["g1"])
check("no problems", n == 0 and "4 renamed" in out, out)
before = len(s.sets)
n, out = go(s)
check("second run sends nothing", len(s.sets) == before and n == 0 and " 0 renamed" in out, out)

s = Server()
n, out = go(s, dry=True)
check("dry run sends nothing and names the changes", not s.sets and "would rename Group fin: tax@example.invalid" in out and "to rename" in out, out)

s = Server()
n, out = go(s, {**CFG, "names": {"Owner@example.invalid": "Rose", "boss@example.invalid": "The Boss"}})
check("names overrides default and may name a personal address", name_of(s, "u2", "a") == "Rose" and name_of(s, "u2", "b") == "The Boss", out)

s = Server(refuse=["g1"])
n, out = go(s)
check("a refused update is a problem, the others proceed", n == 1 and name_of(s, "u1", "b") == "Sender Name" and "not updated" in out, out)

try:
    m.run(Server(), {"default": " "})
    check("empty default refused", False)
except SystemExit:
    check("empty default refused", True)

# --- signature --- (identity-signatures.json: address -> name, text, html with {name} unresolved)
TEAM = {"name": "Sender Name", "html": "<div>{name}</div><a href=\"https://x.example.invalid\">x</a>", "text": "{name}\nx"}
SIG = {"fin@example.invalid": TEAM, "tax@example.invalid": TEAM,
       "boss@example.invalid": {"name": "Boss & Co", "html": "<div>{name}</div>", "text": "{name}\nowner data"},
       "robin@example.invalid": {"name": None, "html": "<div>Robin</div>", "text": "Robin"}}
CFGS = {**CFG, "names": {"boss@example.invalid": "Boss & Co"}}


def sig_of(s, acct, i, field="textSignature"):
    return next(x for x in s.ids[acct] if x["id"] == i).get(field)


s = Server()
lines = []
n = m.run(s, CFGS, False, lines.append, sig=SIG)
out = "\n".join(lines)
check("team identity gets text and html with the team name", sig_of(s, "g1", "a") == "Sender Name\nx" and sig_of(s, "g1", "a", "htmlSignature") == "<div>Sender Name</div><a href=\"https://x.example.invalid\">x</a>", out)
check("alias identities of a team account get it", sig_of(s, "g1", "b") == "Sender Name\nx", out)
check("a member's identity for a team address and its alias get it (the owner's data, written by a member)", sig_of(s, "u1", "b") == "Sender Name\nx" and sig_of(s, "u1", "c") == "Sender Name\nx", out)
check("a personal address with a declared name gets its entry with that name, escaped in html", sig_of(s, "u2", "b") == "Boss & Co\nowner data" and sig_of(s, "u2", "b", "htmlSignature") == "<div>Boss &amp; Co</div>", out)
check("a personal address without a declared name keeps its name and gets its entry (the generator wrote the directory name into it)", name_of(s, "u1", "a") == "Robin" and sig_of(s, "u1", "a") == "Robin" and sig_of(s, "u1", "a", "htmlSignature") == "<div>Robin</div>", out)
check("addresses not in the file keep their signature (receive-only, wildcard, owner's other address)", sig_of(s, "g2", "a") == "sig" and sig_of(s, "u1", "d") == "sig" and sig_of(s, "u2", "a") == "sig" and sig_of(s, "u2", "c") == "sig", out)
check("bcc and address survive", next(i for i in s.ids["g1"] if i["id"] == "b")["bcc"] and not any("email" in p or "bcc" in p for a in s.sets for p in a["update"].values()), s.sets)
check("summary counts signatures", n == 0 and "signatures set" in out and " 0 signatures set" not in out, out)
before = len(s.sets)
lines = []
m.run(s, CFGS, False, lines.append, sig=SIG)
check("second run with signatures sends nothing", len(s.sets) == before and "0 signatures set" in lines[-1] and " 0 renamed" in lines[-1], lines)

s = Server()
lines = []
m.run(s, CFGS, True, lines.append, sig=SIG)
check("dry run names the signatures and sends nothing", not s.sets and any("would set signature Group fin: tax@example.invalid" in l for l in lines) and "signatures to set" in lines[-1], lines)

s = Server()
s.ids["g1"][0].update(textSignature="Sender Name\nx", htmlSignature="<div>Sender Name</div><a href=\"https://x.example.invalid\">x</a>", name="Sender Name")
m.run(s, CFGS, False, lambda l: None, sig=SIG)
check("an identity that is right already is not sent", all("a" not in a["update"] for a in s.sets if a["accountId"] == "g1"), s.sets)

s = Server()
m.run(s, CFG, False, lambda l: None)
check("without the signature file no signature is touched", all(i["textSignature"] == "sig" for v in s.ids.values() for i in v) and not any("textSignature" in p for a in s.sets for p in a["update"].values()), s.sets)

# a personal address that the generator names (first name field and last name) is renamed to that name, with no entry in sender-names.json
SIG2 = {**SIG, "robin@example.invalid": {"name": "Robin Example", "html": "<div>Robin Example</div>", "text": "Robin Example"}}
s = Server()
lines = []
n = m.run(s, CFG, False, lines.append, sig=SIG2)
check("a generated name renames a personal address that sender-names.json does not list", name_of(s, "u1", "a") == "Robin Example" and sig_of(s, "u1", "a") == "Robin Example" and n == 0, lines)
before = len(s.sets)
m.run(s, CFG, False, lines.append, sig=SIG2)
check("and a second run sends nothing", len(s.sets) == before, lines)

# an address that is nobody's sender
UNSENT = {**CFG, "no_sender": ["Boss@example.invalid"]}
s = Server()
n, out = go(s, UNSENT)[:2]
check("the sender entry of a no_sender address is removed, the others stay", [i["email"] for i in s.ids["u2"]] == ["owner@example.invalid", "catchall@example.invalid"] and n == 0, out)
check("nothing is removed in the other accounts", all("destroy" not in a for a in s.sets if a["accountId"] != "u2"), s.sets)
before = len(s.sets)
go(s, UNSENT)
check("a second run sends nothing", len(s.sets) == before, s.sets)
s = Server()
n, out = go(s, UNSENT, dry=True)[:2]
check("a dry run names it and removes nothing", not s.sets and "would remove the sender User owner: boss@example.invalid" in str(out), out)
for wrong in ("boss@example.invalid", ["boss"], {"boss@example.invalid": True}, False, None, ["@"], ["a@@example.invalid"], ["*@example.invalid"], [" boss@example.invalid"]):
    try:
        go(Server(), {**CFG, "no_sender": wrong})
        check(f"no_sender {wrong!r} is refused", False)
    except SystemExit as e:
        check(f"no_sender {wrong!r} is refused", "not a list" in str(e), e)
s = Server()
s.keep = {"u2"}
n, out = go(s, UNSENT)[:2]
check("a refused removal is a problem", n == 1 and "not removed" in str(out), out)

if fails:
    print(f"{fails} self-test(s) failed", file=sys.stderr)
    sys.exit(1)
print("all self-tests passed")
