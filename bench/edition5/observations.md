# Edition 4 access experiment observations

Run on 20 December 2026 using the existing 0.3.0-dev.2 Kit from 869a52d. [Source, expected behavior and reproduction](access.md). These are offline checks and local BEAM executions. No fresh model trials or service guarantees are inferred.

| Application | Change | First observation |
|---|---|---|
| Policy | Original rule | Check passed. The program printed `baseline`. |
| Policy | Draft minimum from 2 to 1 | Check passed. The program printed `expanded`. |
| Policy | Direct branching with the same new threshold | Check passed. The program printed `expanded`. |
| Policy | Receive gate as a function parameter | E203 at src/policy.aivl 2:7. The parameter has no effect contract. |
| Policy | Use Device in place of Member | T001 at src/main.aivl 5:21. The same field shape does not grant nominal compatibility. |
| Policy | Attempt to print from the policy without a grant | E301 at src/policy.aivl 4:11. The application's console permission does not transfer to the policy. |
| Named callbacks | Pure key, gate, add and show | Check passed. The program printed `expected` after two matching receipts at revision one. |
| Named callbacks | Print in key with an existing module grant | E207 at src/main.aivl 2:31. A callback in this position must be pure. |

The initial two-resource probe checked five decisions. A further control added an always-closed target to exercise both rule variants. The sixth observation was false in the baseline and both replacements. This comparison checks the same three nominal types with the same manifest. A separate local experiment assigning a function directly to a variable also failed E203. An anonymous function using a braced body failed earlier with P007 under this grammar. Those last two attempts did not establish the behavior of authorized callback positions, which were tested separately above.
