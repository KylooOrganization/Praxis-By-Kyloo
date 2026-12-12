'use client';

import { deleteUserAction, setUserRoleAction, setUserStatusAction } from '@/app/(privado)/admin/actions';
import { RowActions } from '@/components/molecules/RowActions';
import { type AdminUser, fechaYHora, nombreDe } from '@/lib/admin/admin';
import { Badge, type DataColumn, DataTable, useAccion } from '@praxis/commons';
import { useMemo, useState } from 'react';
import { ADMIN_USER_INITIAL_STATE } from '@/lib/admin/action-state';
import { HardDeleteDialog } from './HardDeleteDialog';

export interface UsersTableProps {
  usuarios: AdminUser[];
  /** Quién mira, para apagar las acciones de su propia fila. */
  miId: string;
}

/**
 * Las cuentas, con lo que se puede hacer sobre cada una.
 *
 * Suspender y dar o quitar administración son cambios de un clic y reversibles,
 * así que no llevan diálogo; borrar sí, y pide escribir el nombre.
 */
export function UsersTable({ usuarios, miId }: UsersTableProps) {
  const [borrarA, setBorrarA] = useState<AdminUser | null>(null);
  const [, cambiarEstado] = useAccion(setUserStatusAction, ADMIN_USER_INITIAL_STATE);
  const [, cambiarRol] = useAccion(setUserRoleAction, ADMIN_USER_INITIAL_STATE);

  const enviar = (accion: (datos: FormData) => void, campos: Record<string, string>) => {
    const datos = new FormData();
    for (const [clave, valor] of Object.entries(campos)) datos.set(clave, valor);
    accion(datos);
  };

  const columnas = useMemo<DataColumn<AdminUser>[]>(
    () => [
      {
        key: 'cuenta',
        header: 'Cuenta',
        track: { fr: 2.4 },
        mobileLabel: false,
        cell: (usuario) => (
          <div className="min-w-0">
            <p className="truncate font-sans text-sm font-semibold text-text-primary">
              {nombreDe(usuario)}
              {usuario.id === miId && <span className="font-normal text-white"> (tú)</span>}
            </p>
            <p className="truncate font-sans text-xs text-white">{usuario.email}</p>
          </div>
        ),
      },
      {
        key: 'estado',
        header: 'Estado',
        track: { fr: 1 },
        cell: (usuario) =>
          usuario.suspended ? (
            <Badge variant="error">Suspendida</Badge>
          ) : (
            <Badge variant="success">Activa</Badge>
          ),
      },
      {
        key: 'rol',
        header: 'Rol global',
        mobileLabel: 'Rol',
        track: { fr: 1 },
        cell: (usuario) => (
          <Badge variant={usuario.isAdmin ? 'accent' : 'primary'}>
            {usuario.isAdmin ? 'Administración' : 'Usuario'}
          </Badge>
        ),
      },
      {
        key: 'organizaciones',
        header: 'Organizaciones',
        mobileLabel: 'Organizaciones',
        track: { fr: 1 },
        cell: (usuario) => (
          <p className="font-sans text-xs tabular-nums text-white">{usuario.organizations}</p>
        ),
      },
      {
        key: 'alta',
        header: 'Se registró',
        track: { fr: 1.1 },
        cell: (usuario) => (
          <p className="truncate font-sans text-xs text-white">{fechaYHora(usuario.createdAt)}</p>
        ),
      },
      {
        key: 'acciones',
        header: 'Acciones',
        track: { rem: 6 },
        align: 'end',
        mobileLabel: false,
        cell: (usuario) => {
          const bloqueo =
            usuario.id === miId
              ? 'No puedes administrar tu propia cuenta desde el panel.'
              : undefined;
          return (
            <RowActions
              label={nombreDe(usuario)}
              actions={[
                {
                  id: 'estado',
                  label: usuario.suspended ? 'Reactivar cuenta' : 'Suspender cuenta',
                  tone: usuario.suspended ? 'default' : 'danger',
                  disabledReason: bloqueo,
                  onSelect: () =>
                    enviar(cambiarEstado, {
                      userId: usuario.id,
                      status: usuario.suspended ? 'ACTIVE' : 'SUSPENDED',
                    }),
                },
                {
                  id: 'rol',
                  label: usuario.isAdmin ? 'Quitar administración' : 'Dar administración',
                  disabledReason: bloqueo,
                  onSelect: () =>
                    enviar(cambiarRol, {
                      userId: usuario.id,
                      role: usuario.isAdmin ? 'USER' : 'ADMIN',
                    }),
                },
                {
                  id: 'borrar',
                  label: 'Borrar cuenta',
                  tone: 'danger',
                  disabledReason: bloqueo,
                  onSelect: () => setBorrarA(usuario),
                },
              ]}
            />
          );
        },
      },
    ],
    [miId, cambiarEstado, cambiarRol],
  );

  return (
    <>
      <DataTable
        columns={columnas}
        rows={usuarios}
        rowKey={(usuario) => usuario.id}
        ariaLabel="Cuentas de la plataforma"
      />

      {borrarA && (
        <HardDeleteDialog
          open
          onClose={() => setBorrarA(null)}
          queCosa="esta cuenta"
          nombre={nombreDe(borrarA)}
          campos={{ userId: borrarA.id, userLabel: nombreDe(borrarA) }}
          accion={deleteUserAction}
          arrastra={['La cuenta y sus sesiones abiertas']}
          conserva={['Sus tareas, comentarios y mensajes, que se leerán como «Usuario eliminado»']}
        />
      )}
    </>
  );
}
