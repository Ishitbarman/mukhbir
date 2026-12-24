import type { FirewallRule } from "./types";

/** A firewall rule, word for word. */
export function RuleFacts({ rule }: { rule: FirewallRule }) {
  const facts: [string, string][] = [
    ["Name", rule.name],
    ["Group", rule.group],
    ["Program", rule.program],
    ["Direction", rule.direction],
    ["Action", rule.action],
    ["Applies to", rule.profiles],
    ["Protocol", rule.protocol],
    ["Turned on", rule.enabled ? "Yes" : "No"],
  ];
  if (rule.limits) facts.push(["Only for", rule.limits]);
  return (
    <dl>
      {facts.map(([name, value]) => (
        <div key={name}>
          <dt>{name}</dt>
          <dd>{value}</dd>
        </div>
      ))}
    </dl>
  );
}
