'use client';

import {
  cambiarMiembroAction,
  invitarMiembroAction,
  quitarMiembroAction,
  retirarInvitacionAction,
} from '@/app/(privado)/main/team/actions';
import { INVITAR_MIEMBRO_INITIAL_STATE, ORGANIZACION_INITIAL_STATE } from '@/lib/main/action-state';
import { Avatar, FloatingLabelInput, avatarHref, useAccion } from '@praxis/commons';
import { useEffect, useId, useRef, useState } from 'react';

export interface MemberRow {
  userId: string;
  name: string;
  email: string;
  avatarUrl: string | null;
  role: 'owner' | 'admin' | 'member';
  seesAllProjects: boolean;
}

export interface PendingInvitation {
  id: string;
  email: string | null;
  organizationRole: string;
  expiresAt: string;
}

const ROLES = [
  { id: 'admin', name: 'Administrador' },
  { id: 'member', name: 'Miembro' },
];

/**
 * Miembros de la organización.
 *
 * Tres papeles —propietario, administrador y miembro— y un interruptor por persona: si ve todos
 * los proyectos de la organización o solo aquellos a los que pertenece. Quién puede cambiar qué
 * lo decide la API; aquí solo se esconde lo que daría 403.
 */
export function MembersPanel({
  organizationId,
  miembros,
  invitaciones,
  miRol,
  miId,
}: {
  organizationId: string;
  miembros: MemberRow[];
  invitaciones: PendingInvitation[];
  miRol: 'owner' | 'admin' | 'member';
  miId: string;
}) {
  const puedeGestionar = miRol === 'owner' || miRol === 'admin';

  return (
    <div className="flex flex-col gap-6">
      {puedeGestionar && <Invitar organizationId={organizationId} puedeNombrarAdmin={miRol === 'owner'} />}

      {invitaciones.length > 0 && puedeGestionar && (
        <div className="flex flex-col gap-2">
          <h3 className="font-sans text-xs font-medium uppercase tracking-wide text-white/60">
            Invitaciones pendientes
          </h3>
          <ul className="divide-y divide-white/5 rounded-xl border border-white/10 bg-surface">
            {invitaciones.map((inv) => (
              <FilaInvitacion key={inv.id} invitacion={inv} />
            ))}
          </ul>
        </div>
      )}

      <div className="overflow-x-auto rounded-xl border border-white/10 bg-surface">
        <table className="w-full text-left font-sans text-sm text-white max-md:block">
          <thead className="border-b border-white/10 bg-white/5 text-xs uppercase text-white/60 max-md:hidden">
            <tr>
              <th className="px-4 py-3 font-medium">Miembro</th>
              <th className="px-4 py-3 font-medium">Rol</th>
              <th className="px-4 py-3 font-medium">Ve todos los proyectos</th>
              <th className="px-4 py-3 font-medium text-right">Acciones</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-white/5 max-md:block">
            {miembros.map((miembro) => (
              <Fila
                key={miembro.userId}
                organizationId={organizationId}
                miembro={miembro}
                miRol={miRol}
                esYo={miembro.userId === miId}
              />
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

function FilaInvitacion({ invitacion }: { invitacion: PendingInvitation }) {
  const [estado, accion, pendiente] = useAccion(retirarInvitacionAction, ORGANIZACION_INITIAL_STATE);
  return (
    <li className="flex items-center justify-between gap-3 px-4 py-3">
      <div className="flex min-w-0 flex-col">
        <span className="truncate font-sans text-sm text-white">
          {invitacion.email ?? 'Invitación por enlace'}
        </span>
        <span className="font-sans text-xs text-white/50">
          {invitacion.organizationRole === 'admin' ? 'Administrador' : 'Miembro'} · caduca el{' '}
          {new Date(invitacion.expiresAt).toLocaleDateString('es-MX')}
        </span>
        {estado.error && <span className="text-[10px] text-error">{estado.error}</span>}
      </div>
      <form action={accion}>
        <input type="hidden" name="invitationId" value={invitacion.id} />
        <button
          type="submit"
          disabled={pendiente}
          className="rounded-md px-3 py-1.5 font-sans text-xs font-medium text-error/80 transition-colors hover:bg-error/20 hover:text-error disabled:opacity-40"
        >
          {pendiente ? '…' : 'Retirar'}
        </button>
      </form>
    </li>
  );
}

function Invitar({
  organizationId,
  puedeNombrarAdmin,
}: {
  organizationId: string;
  puedeNombrarAdmin: boolean;
}) {
  const [state, formAction, pending] = useAccion(
    invitarMiembroAction,
    INVITAR_MIEMBRO_INITIAL_STATE,
  );
  const [role, setRole] = useState('member');
  const correoId = useId();

  return (
    <div className="flex flex-col gap-3">
      <form action={formAction} className="flex flex-wrap items-end gap-3" noValidate>
        <input type="hidden" name="organizationId" value={organizationId} />

        <div className="min-w-[16rem] flex-1">
          <FloatingLabelInput
            id={correoId}
            name="email"
            type="email"
            label="Invitar por correo"
            placeholder="alguien@ejemplo.com"
            maxLength={160}
            required
          />
        </div>

        <div className="w-44">
          <input type="hidden" name="role" value={role} />
          <CustomFloatingRoleSelect
            value={role}
            onChange={setRole}
            options={[
              { value: 'member', label: 'Miembro' },
              ...(puedeNombrarAdmin ? [{ value: 'admin', label: 'Administrador' }] : []),
            ]}
          />
        </div>

        <button
          type="submit"
          disabled={pending}
          className="rounded-md bg-white text-black px-6 h-[58px] font-sans text-sm font-semibold transition-colors hover:bg-white/90 disabled:cursor-not-allowed disabled:opacity-40"
        >
          {pending ? 'Invitando…' : 'Invitar'}
        </button>
      </form>

      {state.error && (
        <p role="alert" className="font-sans text-sm text-error">
          {state.error}
        </p>
      )}

      {state.enlace && (
        <div className="flex flex-col gap-2 border-l-2 border-success/40 py-2 pl-4 bg-success/5 rounded-r-xl mt-2">
          <p className="font-sans text-sm text-white">
            {state.correoEnviado
              ? `Le hemos mandado un correo a ${state.email}.`
              : `Invitación creada para ${state.email}, pero el correo no salió.`}{' '}
            Este enlace también sirve, y no se puede volver a ver:
          </p>
          <code className="block break-all font-mono text-xs text-success bg-black/40 p-2 rounded-lg">
            {state.enlace}
          </code>
        </div>
      )}
    </div>
  );
}

function RoleDropdown({
  value,
  options,
  onChange,
  disabled,
}: {
  value: string;
  options: { id: string; name: string }[];
  onChange: (id: string) => void;
  disabled: boolean;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  const selected = options.find((o) => o.id === value) || options[0];

  useEffect(() => {
    function handleClickOutside(e: MouseEvent) {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    if (open) document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, [open]);

  return (
    <div className="relative" ref={ref}>
      <button
        type="button"
        disabled={disabled}
        onClick={() => setOpen(!open)}
        className="flex w-40 items-center justify-between gap-2 rounded-lg border border-white/10 bg-white/5 px-3 py-1.5 text-left font-sans text-sm text-white transition-colors hover:bg-white/10 disabled:opacity-50"
      >
        <span className="truncate">{selected?.name ?? 'Seleccionar...'}</span>
        <svg
          className={`h-4 w-4 shrink-0 transition-transform ${open ? 'rotate-180' : ''}`}
          fill="none"
          viewBox="0 0 24 24"
          stroke="currentColor"
        >
          <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M19 9l-7 7-7-7" />
        </svg>
      </button>

      {open && (
        <div className="absolute left-0 top-full z-10 mt-1 w-48 overflow-hidden rounded-xl border border-white/10 bg-surface-2 shadow-xl">
          <div className="flex max-h-[200px] flex-col overflow-y-auto p-1 scrollbar-none">
            {options.map((opt) => (
              <button
                type="button"
                key={opt.id}
                onClick={() => {
                  onChange(opt.id);
                  setOpen(false);
                }}
                className={`flex items-center w-full rounded-lg px-3 py-2 text-left font-sans text-sm transition-colors ${
                  value === opt.id ? 'bg-primary/20 text-primary' : 'text-white hover:bg-white/5'
                }`}
              >
                <span className="flex-1 truncate">{opt.name}</span>
                {value === opt.id && (
                  <svg className="h-4 w-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                    <path
                      strokeLinecap="round"
                      strokeLinejoin="round"
                      strokeWidth={2}
                      d="M5 13l4 4L19 7"
                    />
                  </svg>
                )}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

function Fila({
  organizationId,
  miembro,
  miRol,
  esYo,
}: {
  organizationId: string;
  miembro: MemberRow;
  miRol: 'owner' | 'admin' | 'member';
  esYo: boolean;
}) {
  const [quitar, quitarAction, quitando] = useAccion(
    quitarMiembroAction,
    ORGANIZACION_INITIAL_STATE,
  );
  const [cambio, cambioAction, cambiando] = useAccion(
    cambiarMiembroAction,
    ORGANIZACION_INITIAL_STATE,
  );
  const esDueño = miembro.role === 'owner';
  /* Un administrador gestiona miembros; solo el propietario toca a otros administradores. */
  const seLePuedeTocar =
    !esDueño && (miRol === 'owner' || (miRol === 'admin' && miembro.role === 'member'));
  const puedeCambiarRol = !esDueño && miRol === 'owner';

  function enviar(campos: Record<string, string>) {
    const datos = new FormData();
    datos.set('organizationId', organizationId);
    datos.set('userId', miembro.userId);
    for (const [k, v] of Object.entries(campos)) datos.set(k, v);
    cambioAction(datos);
  }

  return (
    <tr className="group transition-colors hover:bg-white/[0.02] max-md:flex max-md:flex-wrap max-md:items-center max-md:gap-x-3 max-md:gap-y-2 max-md:px-4 max-md:py-3">
      <td className="px-4 py-3 align-middle max-md:w-full max-md:p-0">
        <div className="flex items-center gap-3">
          <Avatar label={miembro.name} src={avatarHref(miembro.avatarUrl)} size="sm" />
          <div className="flex flex-col min-w-0">
            <span className="truncate font-medium text-white">
              {miembro.name}
              {esYo && <span className="ml-2 text-xs text-white/50">(tú)</span>}
            </span>
            <span className="truncate text-xs text-white/50">{miembro.email}</span>
            {(quitar.error || cambio.error) && (
              <span className="text-[10px] text-error mt-0.5">{quitar.error ?? cambio.error}</span>
            )}
          </div>
        </div>
      </td>
      <td className="px-4 py-3 align-middle max-md:p-0">
        {esDueño ? (
          <span className="inline-flex items-center rounded-md border border-primary/40 bg-primary/15 px-2 py-0.5 text-xs font-medium text-primary">
            Propietario
          </span>
        ) : puedeCambiarRol ? (
          <RoleDropdown
            value={miembro.role}
            options={ROLES}
            disabled={cambiando}
            onChange={(role) => role !== miembro.role && enviar({ role })}
          />
        ) : (
          <span className="inline-flex items-center rounded-md border border-white/[0.12] bg-white/[0.04] px-2 py-0.5 text-xs font-medium text-white">
            {miembro.role === 'admin' ? 'Administrador' : 'Miembro'}
          </span>
        )}
      </td>
      <td className="px-4 py-3 align-middle max-md:p-0">
        {esDueño || miembro.role === 'admin' ? (
          <span className="text-xs text-white/50">Siempre</span>
        ) : (
          <button
            type="button"
            role="switch"
            aria-checked={miembro.seesAllProjects}
            aria-label="Ve todos los proyectos de la organización"
            disabled={!seLePuedeTocar || cambiando}
            onClick={() => enviar({ seesAllProjects: String(!miembro.seesAllProjects) })}
            className={`relative h-5 w-9 rounded-full transition-colors disabled:opacity-50 ${
              miembro.seesAllProjects ? 'bg-primary' : 'bg-white/20'
            }`}
          >
            <span
              className={`absolute top-0.5 h-4 w-4 rounded-full bg-white transition-all ${
                miembro.seesAllProjects ? 'left-[18px]' : 'left-0.5'
              }`}
            />
          </button>
        )}
      </td>
      <td className="px-4 py-3 text-right align-middle max-md:ml-auto max-md:p-0">
        {seLePuedeTocar && (
          <form action={quitarAction} className="inline-block">
            <input type="hidden" name="organizationId" value={organizationId} />
            <input type="hidden" name="userId" value={miembro.userId} />
            <button
              type="submit"
              disabled={quitando}
              className="rounded-md px-3 py-1.5 font-sans text-xs font-medium text-error/80 transition-colors hover:bg-error/20 hover:text-error disabled:opacity-40"
            >
              {quitando ? '…' : 'Quitar'}
            </button>
          </form>
        )}
      </td>
    </tr>
  );
}

function CustomFloatingRoleSelect({
  value,
  onChange,
  options,
}: { value: string; onChange: (v: string) => void; options: { value: string; label: string }[] }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const selected = options.find((o) => o.value === value) || options[0];

  useEffect(() => {
    function handleClickOutside(e: MouseEvent) {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    if (open) document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, [open]);

  return (
    <div className="relative" ref={ref}>
      <button
        type="button"
        onClick={() => setOpen(!open)}
        className={`group relative flex w-full h-[58px] items-center justify-between border ${open ? 'border-primary ring-1 ring-primary' : 'border-white/20'} rounded-md px-3 pt-6 pb-2 transition-all bg-transparent text-white outline-none text-base text-left`}
      >
        <span
          className={`absolute top-2 left-3 text-xs pointer-events-none transition-colors ${open ? 'text-primary' : 'text-white'}`}
        >
          Rol
        </span>
        <span className="truncate">{selected?.label}</span>
        <svg
          className={`h-4 w-4 shrink-0 transition-transform ${open ? 'rotate-180 text-primary' : 'text-white/50'}`}
          fill="none"
          viewBox="0 0 24 24"
          stroke="currentColor"
        >
          <path strokeLinecap="round" strokeLinejoin="round" strokeWidth={2} d="M19 9l-7 7-7-7" />
        </svg>
      </button>

      {open && (
        <div className="absolute left-0 top-full z-20 mt-1 w-full overflow-hidden rounded-xl border border-white/10 bg-surface-2 shadow-xl">
          <div className="flex flex-col p-1">
            {options.map((opt) => (
              <button
                type="button"
                key={opt.value}
                onClick={() => {
                  onChange(opt.value);
                  setOpen(false);
                }}
                className={`flex items-center w-full rounded-lg px-3 py-2.5 text-left font-sans text-sm transition-colors ${
                  value === opt.value ? 'bg-primary/20 text-primary' : 'text-white hover:bg-white/5'
                }`}
              >
                <span className="flex-1 truncate">{opt.label}</span>
                {value === opt.value && (
                  <svg className="h-4 w-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
                    <path
                      strokeLinecap="round"
                      strokeLinejoin="round"
                      strokeWidth={2}
                      d="M5 13l4 4L19 7"
                    />
                  </svg>
                )}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
