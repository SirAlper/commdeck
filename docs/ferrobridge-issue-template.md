# Template: filing a ferrobridge finding upstream

Every blocking finding in [`ferrobridge-feedback.md`](ferrobridge-feedback.md) becomes an issue in the ferrobridge repository before v0.1 (PRD success metric). One issue per finding; copy the block below.

~~~markdown
**Finding**: FB-NNN — <one line, the same as the feedback log>
**Severity in CommDeck**: 🔴 blocking | 🟠 needs a workaround | 🟡 friction | 🔵 documentation
**ferrobridge**: ferrobridge-cli 0.3.x, ferrobridge 0.3.x, ferrobridge-build 0.3.x (from crates.io)
**libclang / OS**: <version>, <macOS or Linux version>

### Minimal header
<!-- The smallest self-contained header that shows it; no CommDeck or vendored code needed. -->
```cpp
#include <cstddef>
namespace demo { std::size_t f(); }
```

### Command
```bash
ferrobridge generate demo.h --out-dir out -- -std=c++17
```

### Expected
<!-- What an outside user would expect, and why (README section, similar tools). -->

### Actual
<!-- Exact output: the "not bound" line, the error, or the generated code. -->

### Workaround in CommDeck
<!-- Annotation or facade, with its size; link to the file. -->

### Suggestion
<!-- Optional: what would remove the workaround. -->
~~~
