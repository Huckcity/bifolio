import { useCallback, useEffect, useState } from "react";
import {
  TmsApiError,
  TmsClient,
  type AuditLogRecord,
  type SubscriptionResponse,
  type TmsRole,
  type UserRecord,
} from "../lib/tmsApi";

interface TeamAdminPanelProps {
  client: TmsClient;
  currentUserId: string;
  userRole: TmsRole;
  onTenantUpdated: () => Promise<void>;
}

const ALL_ROLES: TmsRole[] = ["admin", "manager", "reviewer", "translator"];

export function TeamAdminPanel({
  client,
  currentUserId,
  userRole,
  onTenantUpdated,
}: TeamAdminPanelProps) {
  const isAdmin = userRole === "admin";
  const canViewAdmin = userRole === "admin" || userRole === "manager";

  const [members, setMembers] = useState<UserRecord[]>([]);
  const [auditLogs, setAuditLogs] = useState<AuditLogRecord[]>([]);
  const [subscription, setSubscription] = useState<SubscriptionResponse | null>(null);
  const [loading, setLoading] = useState(true);

  const [inviteEmail, setInviteEmail] = useState("");
  const [inviteName, setInviteName] = useState("");
  const [invitePassword, setInvitePassword] = useState("");
  const [inviteRole, setInviteRole] = useState<TmsRole>("translator");
  const [inviting, setInviting] = useState(false);

  const [licenceKey, setLicenceKey] = useState("");
  const [activating, setActivating] = useState(false);

  const [notice, setNotice] = useState<string | null>(null);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const loadAdminData = useCallback(async () => {
    if (!canViewAdmin) {
      setLoading(false);
      return;
    }
    setLoading(true);
    setErrorMsg(null);
    try {
      const [m, logs, sub] = await Promise.all([
        client.listMembers(),
        client.listAuditLogs(80),
        client.getSubscription(),
      ]);
      setMembers(m);
      setAuditLogs(logs);
      setSubscription(sub);
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not load team records.");
    } finally {
      setLoading(false);
    }
  }, [client, canViewAdmin]);

  useEffect(() => {
    void loadAdminData();
  }, [loadAdminData]);

  const handleInviteMember = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    setNotice(null);
    setInviting(true);
    try {
      const created = await client.createMember({
        email: inviteEmail.trim(),
        display_name: inviteName.trim() || undefined,
        password: invitePassword,
        role: inviteRole,
      });
      setInviteEmail("");
      setInviteName("");
      setInvitePassword("");
      setNotice(`Added ${created.email} with ${created.role} permissions.`);
      await loadAdminData();
      await onTenantUpdated();
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not invite team member.");
    } finally {
      setInviting(false);
    }
  };

  const handleUpdateMember = async (
    userId: string,
    patch: { role?: TmsRole; active?: boolean }
  ) => {
    setErrorMsg(null);
    setNotice(null);
    try {
      const updated = await client.updateMember(userId, patch);
      setMembers((prev) => prev.map((m) => (m.id === updated.id ? updated : m)));
      setNotice(
        `Updated ${updated.email}: role=${updated.role}, status=${updated.active ? "active" : "deactivated"}.`
      );
      await loadAdminData();
      await onTenantUpdated();
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Could not update member.");
    }
  };

  const handleApplyLicence = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    setNotice(null);
    setActivating(true);
    try {
      const res = await client.applyLicence(licenceKey.trim());
      setLicenceKey("");
      setNotice(
        `Activated ${res.tenant.plan.toUpperCase()} offline Ed25519 licence (${res.tenant.seat_limit} seats).`
      );
      await loadAdminData();
      await onTenantUpdated();
    } catch (err) {
      setErrorMsg(err instanceof TmsApiError ? err.message : "Licence key verification failed.");
    } finally {
      setActivating(false);
    }
  };

  if (!canViewAdmin) {
    return (
      <section className="tms-section">
        <div className="section-header">
          <div className="folio-num">§04 · Admin</div>
          <div>
            <h2 className="section-title">Team Administration &amp; Audit Ledger</h2>
            <p className="section-lead">
              Member management, offline Ed25519 licences, and audit history require Admin or
              Manager permissions.
            </p>
          </div>
        </div>
        <div className="alert-box">
          Your current role is <span className="mono">{userRole}</span>. Ask your organization Admin
          to adjust roles or export audit logs.
        </div>
      </section>
    );
  }

  return (
    <section className="tms-section">
      <div className="section-header">
        <div className="folio-num">§04 · Admin</div>
        <div>
          <h2 className="section-title">Team Administration, Audit Log &amp; Licence</h2>
          <p className="section-lead">
            Assign Admin, Manager, Reviewer, and Translator roles, activate offline Ed25519 seat
            packs, and review the immutable workspace audit ledger.
          </p>
        </div>
      </div>

      {notice && (
        <div className="alert-box ok tms-compact-alert" role="status">
          {notice}
        </div>
      )}
      {errorMsg && (
        <div className="alert-box error tms-compact-alert" role="alert">
          {errorMsg}
        </div>
      )}

      <div className="sandbox-grid" style={{ marginBottom: 24 }}>
        <div className="panel-card">
          <div className="tms-panel-head">
            <h3>Offline Ed25519 Licence</h3>
            {subscription && (
              <span className="badge badge-ok" data-testid="tms-plan-badge">
                {subscription.tenant.plan.toUpperCase()} · {subscription.seats_used}/
                {subscription.seat_limit} seats
              </span>
            )}
          </div>
          {subscription && (
            <div className="tms-muted" style={{ fontSize: "0.88rem" }}>
              Segment cap:{" "}
              <span className="mono">
                {subscription.max_segments_per_file
                  ? `${subscription.max_segments_per_file} per file`
                  : "Unlimited"}
              </span>{" "}
              · Team features: <span className="mono">{subscription.allows_team_features ? "Enabled" : "Upgrade to Team/Site"}</span>
            </div>
          )}

          {isAdmin ? (
            <form className="tms-form" onSubmit={handleApplyLicence}>
              <div>
                <label className="field-label" htmlFor="tms-licence-key">
                  Signed Ed25519 Licence Key (BFL1-...)
                </label>
                <textarea
                  id="tms-licence-key"
                  data-testid="tms-licence-key"
                  className="text-area code-area"
                  style={{ minHeight: 84 }}
                  value={licenceKey}
                  onChange={(e) => setLicenceKey(e.target.value)}
                  placeholder="Paste your signed BFL1-... licence key to verify offline..."
                />
              </div>
              <div>
                <button
                  type="submit"
                  className="btn btn-primary btn-sm"
                  disabled={activating || !licenceKey.trim()}
                  data-testid="tms-apply-licence-btn"
                >
                  {activating ? "Verifying..." : "Verify & Activate Licence"}
                </button>
              </div>
            </form>
          ) : (
            <div className="alert-box">Only organization Admins can apply licence keys.</div>
          )}
        </div>

        <div className="panel-card">
          <div className="tms-panel-head">
            <h3>Invite Team Member</h3>
            <span className="badge badge-info">RBAC Enforced</span>
          </div>
          {isAdmin ? (
            <form className="tms-form" onSubmit={handleInviteMember}>
              <div className="tms-grid-2">
                <div>
                  <label className="field-label" htmlFor="tms-invite-email">
                    Member Email
                  </label>
                  <input
                    id="tms-invite-email"
                    data-testid="tms-invite-email"
                    className="text-input"
                    type="email"
                    required
                    value={inviteEmail}
                    onChange={(e) => setInviteEmail(e.target.value)}
                    placeholder="translator@company.com"
                  />
                </div>
                <div>
                  <label className="field-label" htmlFor="tms-invite-name">
                    Display Name
                  </label>
                  <input
                    id="tms-invite-name"
                    className="text-input"
                    type="text"
                    value={inviteName}
                    onChange={(e) => setInviteName(e.target.value)}
                    placeholder="Henrik Solberg"
                  />
                </div>
              </div>
              <div className="tms-grid-2">
                <div>
                  <label className="field-label" htmlFor="tms-invite-password">
                    Initial Password (10+ chars)
                  </label>
                  <input
                    id="tms-invite-password"
                    data-testid="tms-invite-password"
                    className="text-input"
                    type="password"
                    required
                    minLength={10}
                    value={invitePassword}
                    onChange={(e) => setInvitePassword(e.target.value)}
                  />
                </div>
                <div>
                  <label className="field-label" htmlFor="tms-invite-role">
                    Role
                  </label>
                  <select
                    id="tms-invite-role"
                    data-testid="tms-invite-role"
                    className="select-input"
                    value={inviteRole}
                    onChange={(e) => setInviteRole(e.target.value as TmsRole)}
                  >
                    {ALL_ROLES.map((r) => (
                      <option key={r} value={r}>
                        {r.charAt(0).toUpperCase() + r.slice(1)}
                      </option>
                    ))}
                  </select>
                </div>
              </div>
              <div>
                <button
                  type="submit"
                  className="btn btn-ink btn-sm"
                  disabled={inviting}
                  data-testid="tms-invite-submit"
                >
                  {inviting ? "Adding Member..." : "Create Member Account"}
                </button>
              </div>
            </form>
          ) : (
            <div className="alert-box">Only organization Admins can invite or update members.</div>
          )}
        </div>
      </div>

      <h3 style={{ marginBottom: 10 }}>Member Roster ({members.length})</h3>
      <div className="table-wrap" style={{ marginBottom: 26 }}>
        <table className="editorial-table" data-testid="tms-members-table">
          <thead>
            <tr>
              <th>Member</th>
              <th>Email</th>
              <th>Role</th>
              <th>Status</th>
              <th>Action</th>
            </tr>
          </thead>
          <tbody>
            {loading && members.length === 0 && (
              <tr>
                <td colSpan={5} className="tms-muted">
                  Loading members...
                </td>
              </tr>
            )}
            {members.map((m) => (
              <tr key={m.id}>
                <td>{m.display_name}</td>
                <td className="mono">{m.email}</td>
                <td>
                  {isAdmin && m.id !== currentUserId ? (
                    <select
                      className="select-input tms-inline-select"
                      aria-label={`Role for ${m.email}`}
                      value={m.role}
                      onChange={(e) =>
                        void handleUpdateMember(m.id, { role: e.target.value as TmsRole })
                      }
                    >
                      {ALL_ROLES.map((r) => (
                        <option key={r} value={r}>
                          {r}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <span className="badge badge-info">{m.role}</span>
                  )}
                </td>
                <td>
                  <span className={`badge ${m.active ? "badge-ok" : "badge-error"}`}>
                    {m.active ? "Active" : "Disabled"}
                  </span>
                </td>
                <td>
                  {isAdmin && m.id !== currentUserId ? (
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => void handleUpdateMember(m.id, { active: !m.active })}
                    >
                      {m.active ? "Deactivate" : "Reactivate"}
                    </button>
                  ) : (
                    <span className="tms-muted mono" style={{ fontSize: "0.78rem" }}>
                      {m.id === currentUserId ? "Current session" : "Read only"}
                    </span>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>

      <div className="tms-panel-head" style={{ marginBottom: 10 }}>
        <h3>Immutable Audit Log ({auditLogs.length})</h3>
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          onClick={() => void loadAdminData()}
        >
          Refresh Ledger
        </button>
      </div>
      <div className="table-wrap">
        <table className="editorial-table" data-testid="tms-audit-table">
          <thead>
            <tr>
              <th>Timestamp</th>
              <th>Actor</th>
              <th>Action</th>
              <th>Resource</th>
              <th>Details</th>
            </tr>
          </thead>
          <tbody>
            {auditLogs.map((entry) => (
              <tr key={entry.id}>
                <td className="mono" style={{ fontSize: "0.78rem", whiteSpace: "nowrap" }}>
                  {entry.created_at.replace("T", " ").slice(0, 19)} UTC
                </td>
                <td className="mono" style={{ fontSize: "0.8rem" }}>
                  {entry.actor_email || "system"}
                </td>
                <td>
                  <span className="badge badge-info">{entry.action}</span>
                </td>
                <td className="mono" style={{ fontSize: "0.8rem" }}>
                  {entry.resource_type}
                </td>
                <td className="mono" style={{ fontSize: "0.76rem", color: "var(--ink-muted)" }}>
                  {JSON.stringify(entry.detail)}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}
