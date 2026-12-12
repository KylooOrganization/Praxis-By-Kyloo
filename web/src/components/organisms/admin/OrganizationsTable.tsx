'use client';

import { deleteOrganizationAction } from '@/app/(privado)/admin/actions';
import { RowActions } from '@/components/molecules/RowActions';
import { type AdminOrganization, fechaYHora } from '@/lib/admin/admin';
import { type DataColumn, DataTable } from '@praxis/commons';
import { useMemo, useState } from 'react';
import { HardDeleteDialog } from './HardDeleteDialog';

/** Las organizaciones de toda la instalación, con la opción de borrarlas. */
export function OrganizationsTable({ organizaciones }: { organizaciones: AdminOrganization[] }) {
  const [borrarA, setBorrarA] = useState<AdminOrganization | null>(null);

  const columnas = useMemo<DataColumn<AdminOrganization>[]>(
    () => [
      {
        key: 'nombre',
        header: 'Organización',
        track: { fr: 2.4 },
        mobileLabel: false,
        cell: (org) => (
          <div className="min-w-0">
            <p className="truncate font-sans text-sm font-semibold text-text-primary">{org.name}</p>
            {org.slug && <p className="truncate font-sans text-xs text-white">{org.slug}</p>}
          </div>
        ),
      },
      {
        key: 'miembros',
        header: 'Miembros',
        track: { fr: 1 },
        cell: (org) => <p className="font-sans text-xs tabular-nums text-white">{org.members}</p>,
      },
      {
        key: 'proyectos',
        header: 'Proyectos',
        track: { fr: 1 },
        cell: (org) => <p className="font-sans text-xs tabular-nums text-white">{org.projects}</p>,
      },
      {
        key: 'alta',
        header: 'Creada',
        track: { fr: 1.1 },
        cell: (org) => (
          <p className="truncate font-sans text-xs text-white">{fechaYHora(org.createdAt)}</p>
        ),
      },
      {
        key: 'acciones',
        header: 'Acciones',
        track: { rem: 6 },
        align: 'end',
        mobileLabel: false,
        cell: (org) => (
          <RowActions
            label={org.name}
            actions={[
              {
                id: 'borrar',
                label: 'Borrar organización',
                tone: 'danger',
                onSelect: () => setBorrarA(org),
              },
            ]}
          />
        ),
      },
    ],
    [],
  );

  return (
    <>
      <DataTable
        columns={columnas}
        rows={organizaciones}
        rowKey={(org) => org.id}
        ariaLabel="Organizaciones de la plataforma"
      />
      {borrarA && (
        <HardDeleteDialog
          open
          onClose={() => setBorrarA(null)}
          queCosa="esta organización"
          nombre={borrarA.name}
          campos={{ organizationId: borrarA.id, organizationLabel: borrarA.name }}
          accion={deleteOrganizationAction}
          arrastra={[
            `Sus ${borrarA.projects} proyectos, con tableros, tareas, documentos y chats`,
            'Las invitaciones y los papeles de sus miembros',
          ]}
          conserva={['Las cuentas de sus miembros']}
        />
      )}
    </>
  );
}
