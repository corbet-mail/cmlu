#!/usr/bin/env python3
"""Self-test of cmlu-members-apply against a mock of Stalwart's JMAP answers (invented people at example.invalid). Run:
python3 -I tests/members-apply.test.py
Proves: an equal server changes nothing; a differing set is replaced by exactly the declared set (only memberGroupIds of that account is sent); dry run sends
nothing; a team the server lacks is a problem that changes nothing for that person while others proceed; a Group account used
as a person is refused; a plan user without memberGroupIds is left alone; a server user not in the plan is only reported; a failed read-back is a problem;
a malformed ref is a problem. Creation (a plan account the server lacks): a missing User is created with exactly the plan's fields and gets its teams, a
missing Group is created first (its ref in a User's teams resolves to the new id), a second run changes nothing, a dry run sends nothing, a refused create and an
unresolved team ref and a domain the server lacks and a plan item with a credential are problems that do not stop the others, a read-back that differs is a problem.
Addresses: a missing alias is added in the plan's order and nothing else of the account is sent; an alias only the server has
is kept at the end and named, never removed; equal lists send nothing; a differing order alone is corrected; a plan item without an aliases key is not managed;
a dry run sends nothing; a team account the server lacks, a domain the server lacks and a refused update are problems; a differing description is set."""
import copy
import importlib.machinery
import importlib.util
import os
import sys

sys.dont_write_bytecode = True
here = os.path.dirname(os.path.abspath(__file__))
os.environ.setdefault("STALWART_URL", "https://stalwart.example.invalid:8443")
path = os.path.join(here, "..", "tools", "cmlu-members-apply")
spec = importlib.util.spec_from_loader("members_apply", importlib.machinery.SourceFileLoader("members_apply", path))
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)

fails = 0


def check(what, ok, detail=""):
    global fails
    print(("ok    " if ok else "FAIL  ") + what)
    if not ok:
        fails += 1
        if detail:
            print("        " + str(detail).replace("\n", "\n        "))


def ref(n, d="example.invalid"):
    return f"<ref:Account:{n}|{d}>"


def plan_user(n, teams=None, d="example.invalid"):
    item = {"@type": "User", "name": n, "domainId": f"<ref:Domain:{d}>"}
    if teams is not None:
        item["memberGroupIds"] = {ref(t): True for t in teams}
    return f"{n}|{d}", item


def plan(*users, groups=("ops", "info")):
    items = dict(users)
    for g in groups:
        items[f"{g}|example.invalid"] = {"@type": "Group", "name": g, "domainId": "<ref:Domain:example.invalid>"}
    return {"object": "Account", "items": items}


class Server:
    def __init__(self, accounts, fail_set=False, drop_on_set=False, refuse=(), mangle_create=False):
        self.domains = [{"id": "d1", "name": "example.invalid"}]
        self.accounts = {a["id"]: a for a in accounts}
        self.sent = []
        self.fail_set = fail_set
        self.drop_on_set = drop_on_set
        self.refuse = set(refuse)
        self.mangle_create = mangle_create
        self.created = []

    def __call__(self, method, args):
        if method == "x:Domain/get":
            return {"list": self.domains}
        if method == "x:Account/get":
            ids = args["ids"]
            return {"list": [copy.deepcopy(a) for i, a in self.accounts.items() if ids is None or i in ids]}
        if method == "x:Account/set" and "create" in args:
            (cid, body), = args["create"].items()
            self.created.append(copy.deepcopy(body))
            if body["name"] in self.refuse:
                return {"created": None, "notCreated": {cid: {"type": "forbidden", "description": "refused"}}}
            aid = f"n{len(self.created)}"
            new = {"id": aid, "emailAddress": body["name"] + "@x", **copy.deepcopy(body)}
            if self.mangle_create:
                new["aliases"] = {}
            self.accounts[aid] = new
            return {"created": {cid: {"id": aid}}}
        if method == "x:Account/set":
            self.sent.append(args)
            (aid, patch), = args["update"].items()
            if self.fail_set:
                return {"updated": {}, "notUpdated": {aid: {"type": "invalidPatch"}}}
            if not self.drop_on_set:
                self.accounts[aid].update(copy.deepcopy(patch))
            return {"updated": {aid: None}}
        raise AssertionError(method)


def acct(i, n, t, teams=()):
    return {"id": i, "@type": t, "name": n, "domainId": "d1", "memberGroupIds": {g: True for g in teams}, "aliases": {"0": "x"}, "quotas": {}}


def base(**kw):
    return Server([acct("g1", "ops", "Group"), acct("g2", "info", "Group"),
                   acct("u1", "alice", "User", ["g1"]), acct("u2", "bobby", "User", []), acct("u3", "extra", "User")], **kw)


def go(srv, pl, dry=False):
    lines = []
    n = m.run(srv, pl, dry, lines.append)
    return n, "\n".join(lines)


# equal: nothing sent
s = base()
n, out = go(s, plan(plan_user("alice", ["ops"]), plan_user("bobby", [])))
check("equal server: no change, no problem", n == 0 and not s.sent, out)
check("a server user not in the plan is only reported", "User extra|example.invalid is not in the plan; only reported" in out, out)

# differing: replaced by exactly the declared set; only memberGroupIds is sent
s = base()
n, out = go(s, plan(plan_user("alice", ["ops", "info"]), plan_user("bobby", ["info"])))
check("differing sets are applied", n == 0 and s.accounts["u1"]["memberGroupIds"] == {"g1": True, "g2": True} and s.accounts["u2"]["memberGroupIds"] == {"g2": True}, out)
check("only memberGroupIds is sent, one call per person", len(s.sent) == 2 and all(list(next(iter(x["update"].values()))) == ["memberGroupIds"] for x in s.sent), s.sent)
check("a removal is applied (declared set replaces the server set)", go(s, plan(plan_user("alice", []), plan_user("bobby", ["info"])))[0] == 0 and s.accounts["u1"]["memberGroupIds"] == {}, "")
check("aliases, quotas and the rest are untouched", s.accounts["u1"]["aliases"] == {"0": "x"} and s.accounts["u1"]["quotas"] == {}, "")

# dry run
s = base()
n, out = go(s, plan(plan_user("alice", ["ops", "info"])), dry=True)
check("dry run prints the change and sends nothing", n == 0 and not s.sent and "add [info|example.invalid]" in out and "(dry run)" in out, out)

# problems: others still proceed
s = base()
n, out = go(s, plan(plan_user("ghost", ["ops"]), plan_user("alice", ["ops", "nope"]), plan_user("bobby", ["info"])))
# CHANGED with the creation of accounts: "a plan user the server lacks is a problem" is gone (ghost is now created, see below); the team that the plan does
# not carry at all (no plan Group `nope`) stays the problem of the person that refers to it.
check("a plan user the server lacks is created, not a problem", "members: created User ghost@example.invalid" in out and "no such User" not in out, out)
check("a team the server lacks is a problem, nothing changed for that person", "team nope@example.invalid is no Group account on the server" in out and s.accounts["u1"]["memberGroupIds"] == {"g1": True}, out)
check("the other persons still proceed", s.accounts["u2"]["memberGroupIds"] == {"g2": True} and n == 1, out)
s = base()
n, out = go(s, plan(plan_user("ops", ["info"]), groups=("info",)))
check("a Group account named as a person is refused", n == 1 and not s.sent, out)
n, out = go(base(), plan(plan_user("alice", ["ops"], d="other.invalid")))
check("a user in a domain the server lacks is a problem", n == 1, out)
s = base()
bad = plan(plan_user("alice", ["ops"]))
bad["items"]["alice|example.invalid"]["memberGroupIds"]["not a ref"] = True
n, out = go(s, bad)
check("a malformed ref is a problem and changes nothing", n == 1 and not s.sent and "malformed ref" in out, out)

# not managed
s = base()
n, out = go(s, plan(plan_user("alice", None)))
check("a plan user without memberGroupIds is left alone", n == 0 and not s.sent and "left alone" in out, out)

# server refuses / read-back mismatch
s = base(fail_set=True)
n, out = go(s, plan(plan_user("alice", ["info"])))
check("a refused update is a problem", n == 1 and "not updated: invalidPatch" in out, out)
s = base(drop_on_set=True)
n, out = go(s, plan(plan_user("alice", ["info"])))
check("a read-back that differs is a problem", n == 1 and "read-back differs" in out, out)

# ---- addresses (aliases): added in the plan's order, never removed
def al(*names):
    return {str(i): {"name": n, "domainId": "d1", "enable": True, "description": None} for i, n in enumerate(names)}


def pal(*names, d="example.invalid"):
    return {str(i): {"name": n, "domainId": f"<ref:Domain:{d}>", "enable": True, "description": None} for i, n in enumerate(names)}


def with_aliases(srv, **by_id):
    for i, names in by_id.items():
        srv.accounts[i]["aliases"] = al(*names)
    return srv


def names_of(a):
    return [a["aliases"][k]["name"] for k in sorted(a["aliases"], key=int)]


def aplan(alice=None, ops=None, bobby_teams=()):
    pl = plan(plan_user("alice", ["ops"]), plan_user("bobby", list(bobby_teams)))
    if alice is not None:
        pl["items"]["alice|example.invalid"]["aliases"] = pal(*alice)
    if ops is not None:
        pl["items"]["ops|example.invalid"]["aliases"] = pal(*ops)
    return pl


s = with_aliases(base(), u1=["al", "ali"])
n, out = go(s, aplan(alice=["al", "ali"]))
check("addresses equal: nothing sent", n == 0 and not s.sent and "addresses: 1 accounts unchanged, 0 changed" in out, out)

s = with_aliases(base(), u1=["al"], g1=[])
n, out = go(s, aplan(alice=["alice.a", "al", "ali"], ops=["team"]))
check("missing addresses are added in the plan's order", n == 0 and names_of(s.accounts["u1"]) == ["alice.a", "al", "ali"] and names_of(s.accounts["g1"]) == ["team"], out)
check("only the aliases of that account are sent", len(s.sent) == 2 and all(list(next(iter(x["update"].values()))) == ["aliases"] for x in s.sent), s.sent)
check("the added addresses are named", "addresses add [alice.a@example.invalid, ali@example.invalid]" in out, out)
check("the server's domain id is sent, not the plan's ref", all(r["domainId"] == "d1" for r in s.accounts["u1"]["aliases"].values()), s.accounts["u1"]["aliases"])

s = with_aliases(base(), u1=["old", "al"])
n, out = go(s, aplan(alice=["al", "new"]))
check("an address only the server has is kept at the end, never removed", n == 0 and names_of(s.accounts["u1"]) == ["al", "new", "old"], out)
check("the kept address is named", "address old@example.invalid is on the server but not in the plan; kept" in out, out)
s2 = with_aliases(base(), u1=["al", "new", "old"])
n, out = go(s2, aplan(alice=["al", "new"]))
check("a kept address alone causes no update", n == 0 and not s2.sent, out)

s = with_aliases(base(), u1=["b", "a"])
n, out = go(s, aplan(alice=["a", "b"]))
check("a differing order alone is corrected", n == 0 and names_of(s.accounts["u1"]) == ["a", "b"] and "(order only)" in out, out)

s = with_aliases(base(), u1=["al"])
n, out = go(s, aplan())
check("a plan item without an aliases key is not managed", n == 0 and not s.sent, out)

s = with_aliases(base(), u1=["al"])
n, out = go(s, aplan(alice=["al", "new"]), dry=True)
check("addresses dry run: nothing sent", n == 0 and not s.sent and "(dry run)" in out, out)

s = with_aliases(base(), u1=["al"])
pl = aplan(alice=["al"])
pl["items"]["gone|example.invalid"] = {"@type": "Group", "name": "gone", "domainId": "<ref:Domain:example.invalid>", "aliases": pal("x")}
n, out = go(s, pl)
# CHANGED with the creation of accounts: a plan Group the server lacks used to be a problem ("addresses not set"); it is now created, with its addresses.
check("a plan Group the server lacks is created with its addresses", n == 0 and "members: created Group gone@example.invalid" in out
      and names_of([a for a in s.accounts.values() if a["name"] == "gone"][0]) == ["x"], out)

s = with_aliases(base(), u1=["al"])
pl = aplan(alice=["al"])
pl["items"]["alice|example.invalid"]["aliases"]["1"] = {"name": "x", "domainId": "<ref:Domain:other.invalid>", "enable": True, "description": None}
n, out = go(s, pl)
check("an address in a domain the server lacks is a problem, nothing sent", n == 1 and not s.sent, out)

s = with_aliases(base(fail_set=True), u1=["al"])
n, out = go(s, aplan(alice=["al", "new"]))
check("a refused address update is a problem", n == 1 and "addresses not updated" in out, out)

s = with_aliases(base(drop_on_set=True), u1=["al"])
n, out = go(s, aplan(alice=["al", "new"]))
check("an address read-back that differs is a problem", n == 1 and "read back differ" in out, out)

s = with_aliases(base(), u1=["al"])
pl = aplan(alice=["al"])
pl["items"]["alice|example.invalid"]["description"] = "Alice A."
n, out = go(s, pl)
check("a differing description is set, alone", n == 0 and s.accounts["u1"].get("description") == "Alice A." and s.sent == [{"update": {"u1": {"description": "Alice A."}}}], s.sent)
n, out = go(s, pl)
check("an equal description sends nothing more", n == 0 and len(s.sent) == 1, out)

# ---- creating the accounts that the plan has and the server lacks ----
def pa(*names):
    return {str(i): {"description": None, "domainId": "<ref:Domain:example.invalid>", "enable": True, "name": n} for i, n in enumerate(names)}


def full_user(n, teams, aliases=(), desc="Newbie"):
    k, it = plan_user(n, teams)
    it.update({"aliases": pa(*aliases), "description": desc, "locale": "en-US", "roles": {"@type": "User"}, "quotas": {}, "permissions": {"@type": "Inherit"}})
    return k, it


s = base()
pl = plan(full_user("newbie", ["ops", "fresh"], ["nb", "newbie.b"]), groups=("ops", "info"))
pl["items"]["fresh|example.invalid"] = {"@type": "Group", "name": "fresh", "domainId": "<ref:Domain:example.invalid>", "aliases": pa("fresh-team"), "description": None}
n, out = go(s, pl)
grp, usr = s.created
check("a missing Group is created first, with exactly the plan's fields", s.created[0]["name"] == "fresh" and grp == {"@type": "Group", "name": "fresh", "domainId": "d1", "aliases": {"0": {"description": None, "domainId": "d1", "enable": True, "name": "fresh-team"}}, "description": None}, s.created)
fresh_id = [a["id"] for a in s.accounts.values() if a["name"] == "fresh"][0]
check("a missing User is created with exactly the plan's fields, its refs replaced by ids", usr == {
    "@type": "User", "name": "newbie", "domainId": "d1", "description": "Newbie", "locale": "en-US", "roles": {"@type": "User"}, "quotas": {}, "permissions": {"@type": "Inherit"},
    "aliases": {"0": {"description": None, "domainId": "d1", "enable": True, "name": "nb"}, "1": {"description": None, "domainId": "d1", "enable": True, "name": "newbie.b"}},
    "memberGroupIds": {"g1": True, fresh_id: True}}, usr)
check("no credential is sent", all("credentials" not in c for c in s.created), s.created)
check("a created User then has its teams without a further update", n == 0 and not s.sent and "members: created User newbie@example.invalid" in out, (out, s.sent))
check("one 'created' line per account, names only", out.count("members: created ") == 2 and "1 plan users: 1 unchanged" in out and "2 created" in out, out)
n, out = go(s, pl)
check("a second run creates and changes nothing", n == 0 and len(s.created) == 2 and not s.sent and "0 created" in out, out)

s = base()
n, out = go(s, pl, dry=True)
check("dry run: says what would be created, sends nothing", n == 0 and not s.created and not s.sent and "User newbie|example.invalid: would create (dry run)" in out
      and "Group fresh|example.invalid: would create (dry run)" in out and "2 to create" in out, out)

s = base(refuse=["fresh", "other"])
pl2 = plan(full_user("newbie", ["ops", "fresh"]), full_user("other", ["ops"]), full_user("third", ["info"]))
pl2["items"]["fresh|example.invalid"] = {"@type": "Group", "name": "fresh", "domainId": "<ref:Domain:example.invalid>"}
n, out = go(s, pl2)
check("a refused create is a problem; the account is not created", "Group fresh|example.invalid: not created: forbidden" in out and "User other|example.invalid: not created: forbidden" in out
      and not [a for a in s.accounts.values() if a["name"] in ("fresh", "other")], out)
check("a User whose team was not created is not created (unresolved ref), the others proceed", "does not resolve" in out and not [a for a in s.accounts.values() if a["name"] == "newbie"]
      and [a for a in s.accounts.values() if a["name"] == "third"] and n == 3, (n, out))

s = base()
n, out = go(s, plan(full_user("newbie", ["ops", "ghostteam"])))
check("an unresolved team ref: a problem, the account is not created", n == 1 and not s.created and "ghostteam|example.invalid does not resolve" in out and "no such User" not in out, out)

s = base(mangle_create=True)
n, out = go(s, plan(full_user("newbie", ["ops"], ["nb"])))
check("a read-back that differs is a problem", n >= 1 and "read-back of the created account differs" in out, out)

s = base()
n, out = go(s, plan(plan_user("lost", [], d="other.invalid")))
check("a domain the server lacks: a problem, nothing created", n == 1 and not s.created and "domain other.invalid is not on the server; not created" in out, out)

s = base()
sec = plan(full_user("newbie", ["ops"]))
sec["items"]["newbie|example.invalid"]["credentials"] = {"0": {"@type": "Password", "secret": "<secret:x>"}}
n, out = go(s, sec)
check("a plan item with a credential is not created", n == 1 and not s.created and "carries a credential or secret" in out, out)

s = base()
n, out = go(s, plan(plan_user("alice", ["ops"]), plan_user("bobby", [])))
check("an account that exists is never created again", not s.created, out)

# a credential never appears
check("no credential-looking text in any output", "Basic" not in out and "ADMIN" not in out, out)

if fails:
    print(f"{fails} self-test(s) failed", file=sys.stderr)
    sys.exit(1)
print("all self-tests passed")
