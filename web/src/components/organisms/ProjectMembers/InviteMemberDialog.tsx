'use client';

import { inviteMemberAction } from '@/app/(privado)/projects/[id]/actions';
import { MEMBER_INITIAL_STATE } from '@/lib/projects/action-state';
import {
  Button,
  Input,
  PROJECT_ROLES,
  PROJECT_ROLE_LABELS,
  Select,
  useAccion,
} from '@praxis/commons';
import { createApiClient } from '@praxis/commons/api';
import { useEffect, useId, useMemo, useState } from 'react';

export interface InviteMemberDialogProps {
  projectId: string;
  /** Ids de quien ya está dentro: no se ofrecen como candidatos. */
  excluirIds: string[];
  /** Correos de quien ya está dentro o ya tiene invitación pendiente. */
  excluirCorreos: string[];
  organizationId?: string;
  onClose?: () => void;
}

interface OrganizationMember {
  userId: string;
  email: string;
  name: string | null;
}

const api = createApiClient({ gatewayPath: '/api' });

const MAX_RESULTS = 6;

/**
 * Invitar a un proyecto. Se escribe un correo —o se elige a alguien de la organización—
 * y un rol. Si esa persona ya está en la organización entra directo; si no, recibe una
 * invitación con enlace. El servidor decide cuál de las dos cosas pasa.
 */
export function InviteMemberDialog({
  projectId,
  excluirIds,
  excluirCorreos,
  organizationId,
  onClose,
}: InviteMemberDialogProps) {
  const [state, formAction, pending] = useAccion(inviteMemberAction, MEMBER_INITIAL_STATE);
  const [email, setEmail] = useState('');
  const [role, setRole] = useState<string>('editor');
  const [team, setTeam] = useState<OrganizationMember[]>([]);

  const emailId = useId();
  const roleId = useId();

  useEffect(() => {
    if (state.done) {
      setEmail('');
      onClose?.();
    }
  }, [state, onClose]);

  useEffect(() => {
    if (!organizationId) return;
    let current = true;
    api
      .get<OrganizationMember[]>(`/organizations/${organizationId}/members`)
      .then((members) => {
        if (current) setTeam(members);
      })
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [organizationId]);

  const candidates = useMemo(() => {
    const needle = email.trim().toLowerCase();
    if (!needle) return [];
    return team
      .filter((member) => !excluirIds.includes(member.userId))
      .filter(
        (member) =>
          member.email.toLowerCase().includes(needle) ||
          (member.name ?? '').toLowerCase().includes(needle),
      )
      .slice(0, MAX_RESULTS);
  }, [team, excluirIds, email]);

  const duplicate = excluirCorreos.includes(email.trim().toLowerCase());

  return (
    <div className="rounded-xl border border-white/10 bg-surface p-6">
      <header className="mb-4 flex flex-col gap-1">
        <h3 className="font-sans text-base font-semibold text-white">Invitar al proyecto</h3>
        <p className="font-sans text-sm text-white/60">
          Escribe un correo. Si ya está en la organización entra al momento; si no, le llega una
          invitación.
        </p>
      </header>

      <form action={formAction} className="flex flex-col gap-4">
        <input type="hidden" name="projectId" value={projectId} />
        <input type="hidden" name="organizationId" value={organizationId ?? ''} />

        <div className="flex w-full flex-col items-start gap-4 md:flex-row">
          <div className="flex w-full flex-1 flex-col gap-3">
            <Input
              id={emailId}
              name="email"
              type="email"
              label="Correo"
              placeholder="persona@correo.com"
              value={email}
              onChange={(event) => setEmail(event.target.value)}
              message={duplicate ? 'Esa persona ya está en el proyecto o invitada.' : undefined}
              autoComplete="off"
              fullWidth
            />

            {candidates.length > 0 && (
              <div className="flex flex-col gap-1.5">
                {candidates.map((member) => (
                  <button
                    key={member.userId}
                    type="button"
                    onClick={() => setEmail(member.email)}
                    className="flex flex-col items-start rounded-lg bg-white/[0.03] px-3 py-2 text-left transition-colors hover:bg-white/[0.06]"
                  >
                    <span className="font-sans text-sm text-white">
                      {member.name || member.email}
                    </span>
                    <span className="font-sans text-xs text-white/50">{member.email}</span>
                  </button>
                ))}
              </div>
            )}
          </div>

          <div className="w-full shrink-0 md:w-64">
            <Select
              id={roleId}
              name="role"
              label="Rol asignado"
              value={role}
              onValueChange={setRole}
              options={PROJECT_ROLES.map((value) => ({
                value,
                label: PROJECT_ROLE_LABELS[value],
              }))}
              message="Decide lo que podrá hacer."
              fullWidth
            />
          </div>
        </div>

        {state.error && (
          <p
            role="alert"
            className="rounded-lg border border-error/30 bg-error/10 px-3 py-2 font-sans text-sm text-error"
          >
            {state.error}
          </p>
        )}

        <div className="flex justify-end gap-3">
          <Button type="button" variant="ghost" onClick={() => onClose?.()}>
            Cancelar
          </Button>
          <Button type="submit" isLoading={pending} disabled={!email.trim() || duplicate}>
            Invitar
          </Button>
        </div>
      </form>
    </div>
  );
}
