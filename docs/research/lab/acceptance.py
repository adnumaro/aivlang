"""Replay the specification.md case against a finite in-memory model.

Run python3 acceptance.py > acceptance.json. No AI, Aiv or network required.
Expected results are set outside the model. The channels are observed
separately, but the model and its oracles share an author and a process.
"""
import json
import re
from pathlib import Path


def cases():
    source = Path(__file__).resolve().parents[1] / "specification.md"
    blocks = re.findall(r"^```json\n(.*?)^```$", source.read_text(encoding="utf-8"),
                        flags=re.MULTILINE | re.DOTALL)
    if len(blocks) != 1:
        raise ValueError("Expected one JSON case in specification.md")
    spec = json.loads(blocks[0])
    if spec["contract"] != "publish@1" or spec["covers"] != ["PUB-01", "PUB-02", "PUB-03"]:
        raise ValueError("Review the evaluator for the new contract version")
    if spec["given"]["published"] or spec["steps"] != ["commit_drop_reply", "retry_same_request"]:
        raise ValueError("Expected an unpublished revision, a lost reply after commit and a retry")
    given, request = spec["given"], spec["request"]
    # The first oracle comes from the specification. The checkpoint verifies
    # that the write and notification already existed before the retry.
    yield "documented", given, request, spec["steps"], dict(spec["expect"], after_drop=[1, 1])

    # Variations and predictions written by hand before running the model.
    def expected(replies, count):
        return dict(responses=replies, commits=count, notice_jobs=count,
                    receipt_for=["r17", 42, 7] if count else None)

    for label, votes, reply in [
        ("no_votes", [], "Denied"),
        ("one_vote", [[7, "Ana"]], "Denied"),
        ("same_person", [[7, "Ana"], [7, "Ana"]], "Denied"),
        ("stale_vote", [[7, "Ana"], [6, "Luis"]], "Denied"),
        ("three_people", [[7, "Ana"], [7, "Luis"], [7, "Paz"]], "Published"),
    ]:
        yield (label, dict(given, approvals=votes), request, ["submit"],
               expected([reply], int(reply == "Published")))
    for label, steps, result in [
        ("no_request", [], expected([], 0)),
        ("concurrent_edit", ["edit", "submit"], expected(["Conflict"], 0)),
        ("revocation", ["revoke", "submit"], expected(["Denied"], 0)),
        ("replay", ["submit", "retry_same_request"], expected(["Published", "Published"], 1)),
        ("other_request", ["submit", "submit_other"], expected(["Published", "Conflict"], 1)),
        ("follower_changes", ["submit", "change_followers", "dispatch"],
         dict(expected(["Published"], 1), recipients=["Luz"])),
    ]:
        yield label, given, request, steps, result


def observe(given, request, steps, fault):
    """One project with sequential traces. Lists represent commits and jobs created."""
    chapter, current = given["chapter"], given["current"]
    revision, actor = request["revision"], request["actor"]
    authorized = set(given["authorized"])
    followers = {"Luz", "Sol"}
    commits, jobs, recipients, responses = [], [], [], []
    receipts, checkpoints = {}, {}
    visible_receipt = None

    def submit(key):
        if actor not in authorized and fault != "skip_authorization":
            return "Denied", None
        if revision != current and fault != "ignore_edit":
            return "Conflict", None
        voters = [person for rev, person in given["approvals"]
                  if rev == revision or fault == "mix_revisions"]
        count = len(voters) if fault == "count_rows" else len(set(voters))
        if count < 2 or (fault == "exactly_two" and count > 2):
            return "Denied", None
        if key in receipts and fault != "repeat_write":
            return "Published", receipts[key]
        if commits and key not in receipts and fault != "duplicate_other_request":
            return "Conflict", None
        receipt = [key, chapter, revision + int(fault == "wrong_receipt")]
        if fault != "fake_success":
            commits.append((chapter, revision))
            if fault != "omit_notice":
                jobs.append(followers.copy())
            receipts[key] = receipt
        return "Published", receipt

    for step in steps:
        if step == "edit":
            current += 1
        elif step == "revoke":
            authorized.discard(actor)
        elif step == "change_followers":
            followers = {"Luz", "Mar"}
        elif step == "dispatch":
            for audience in jobs:
                # Each mutation changes one selection criterion.
                if fault == "include_new_followers":
                    audience = followers
                if fault != "ignore_unsubscribes":
                    audience = audience & followers
                recipients.extend(sorted(audience))
            checkpoints["recipients"] = recipients
        elif step in {"submit", "commit_drop_reply", "retry_same_request", "submit_other"}:
            status, receipt = submit("r18" if step == "submit_other" else request["id"])
            if step == "commit_drop_reply":
                checkpoints["after_drop"] = [len(commits), len(jobs)]
                status = "Denied" if fault == "silence_means_denial" else "Pending"
                receipt = None
            responses.append(status)
            if receipt is not None:
                visible_receipt = receipt
        else:
            raise ValueError(f"Unknown step: {step}")
    return dict(responses=responses, commits=len(commits), notice_jobs=len(jobs),
                receipt_for=visible_receipt, **checkpoints)


def evaluate():
    # Each fault must trigger at least this check in the specified case.
    witnesses = {
        "count_rows": ("same_person", "commits"),
        "mix_revisions": ("stale_vote", "commits"),
        "exactly_two": ("three_people", "responses"),
        "ignore_edit": ("concurrent_edit", "commits"),
        "skip_authorization": ("revocation", "commits"),
        "omit_notice": ("documented", "notice_jobs"),
        "silence_means_denial": ("documented", "responses"),
        "repeat_write": ("documented", "commits"),
        "duplicate_other_request": ("other_request", "commits"),
        "fake_success": ("documented", "after_drop"),
        "wrong_receipt": ("documented", "receipt_for"),
        "include_new_followers": ("follower_changes", "recipients"),
        "ignore_unsubscribes": ("follower_changes", "recipients"),
    }
    tests = list(cases())
    reference, detected = {}, {}
    for label, given, request, steps, expected in tests:
        actual = observe(given, request, steps, None)
        if actual != expected:
            raise AssertionError(f"{label}: expected {expected}, observed {actual}")
        reference[label] = actual
    for fault, (target, channel) in witnesses.items():
        differences = {}
        for label, given, request, steps, expected in tests:
            actual = observe(given, request, steps, fault)
            differences[label] = [key for key, value in expected.items() if actual[key] != value]
        if channel not in differences[target]:
            raise AssertionError(f"{fault} passed check {target}.{channel}")
        detected[fault] = {"case": target, "differences": differences[target],
                           "documented_case": bool(differences["documented"]),
                           "responses_only": any("responses" in d for d in differences.values())}
    return dict(contract="publish@1", reference=reference, detected=detected,
                totals=dict(reference_passed=len(reference), detected=len(detected),
                            documented_case=sum(row["documented_case"] for row in detected.values()),
                            responses_only=sum(row["responses_only"] for row in detected.values())))


if __name__ == "__main__":
    print(json.dumps(evaluate(), ensure_ascii=False, separators=(",", ":")))
