import {
  EliminarOrganizacion,
  MembersPanel,
  OrgIdentityForm,
} from '@/components/organisms/Organizations';
import type {
  MemberRow,
  PendingInvitation,
} from '@/components/organisms/Organizations/MembersPanel';
import { AppHeader } from '@praxis/commons';
import { createServerApiClient, loadPrivateChrome } from '@praxis/commons/auth';
import type { Metadata } from 'next';
import { redirect } from 'next/navigation';
import type { ReactNode } from 'react';
import { TeamTabs } from './TeamTabs';

interface OrganizationSummary {
  id: string;
  name: string;
  kind: 'PERSONAL' | 'TEAM';
  role: 'owner' | 'admin' | 'member';
  iconKey: string | null;
  color: string | null;
  imageUrl: string | null;
  memberCount: number;
}

export const metadata: Metadata = { title: 'Equipo' };

export default async function TeamPage({
  searchParams,
}: {
  /** `?tab=ajustes` abre la pestaña de ajustes. */
  searchParams: Promise<{ tab?: string }>;
}) {
  const { tab } = await searchParams;
  const { organizacionActivaId, userId } = await loadPrivateChrome();
  if (!organizacionActivaId) {
    redirect('/main/organizations/new');
  }

  const organizationId = organizacionActivaId;
  const api = createServerApiClient();

  const [org, miembros, invitaciones] = await Promise.all([
    api.get<OrganizationSummary>(`/organizations/${organizationId}`).catch(() => null),
    api.get<MemberRow[]>(`/organizations/${organizationId}/members`).catch(() => null),
    api
      .get<PendingInvitation[]>(`/organizations/${organizationId}/invitations`)
      .catch(() => [] as PendingInvitation[]),
  ]);

  if (!org) {
    return (
      <AppHeader title="Equipo">
        <div className="flex w-full flex-col gap-8 pb-16">
          <header className="flex items-end justify-between border-b border-white/[0.08] pb-6">
            <div className="flex flex-col gap-2">
              <h1 className="font-sans text-2xl font-semibold text-white">Equipo</h1>
              <p className="font-sans text-sm text-white">No se pudo cargar la organización.</p>
            </div>
          </header>
        </div>
      </AppHeader>
    );
  }

  const puedeEditar = org.role === 'owner' || org.role === 'admin';

  return (
    <AppHeader title="Equipo">
      <div className="flex w-full flex-col gap-8 pb-16">
        <header className="flex flex-col gap-2 border-b border-white/[0.08] pb-6">
          <h1 className="font-sans text-3xl font-semibold tracking-tight text-white">
            Gestión de Equipo
          </h1>
          <p className="max-w-2xl font-sans text-sm text-white/70">
            Administra los miembros y lo que ven en{' '}
            <strong className="text-white font-medium">{org.name}</strong>. Ahora mismo hay{' '}
            {org.memberCount} {org.memberCount === 1 ? 'persona' : 'personas'}.
          </p>
        </header>

        <div>
          <TeamTabs
            inicial={tab === 'ajustes' ? 'ajustes' : 'members'}
            members={
              <Seccion
                titulo="Directorio de miembros"
                entradilla="Invita o gestiona los miembros de tu organización."
              >
                {miembros ? (
                  <MembersPanel
                    organizationId={organizationId}
                    miembros={miembros}
                    invitaciones={invitaciones ?? []}
                    miRol={org.role}
                    miId={userId}
                  />
                ) : (
                  <Vacio>No se pudo leer la lista de miembros.</Vacio>
                )}
              </Seccion>
            }
            ajustes={
              <Seccion
                titulo="Identidad de la organización"
                entradilla="El nombre, la imagen, el icono y el color con que se ve en la barra lateral."
              >
                <div className="max-w-xl">
                  <OrgIdentityForm
                    organizationId={organizationId}
                    initialName={org.name}
                    initialIconKey={org.iconKey}
                    initialColor={org.color}
                    initialImageUrl={org.imageUrl ?? null}
                    puedeEditar={puedeEditar}
                  />
                </div>
                {/* Solo su propietario, y nunca la personal. */}
                {org.role === 'owner' && org.kind !== 'PERSONAL' && (
                  <div className="mt-10">
                    <EliminarOrganizacion organizationId={organizationId} nombre={org.name} />
                  </div>
                )}
              </Seccion>
            }
          />
        </div>
      </div>
    </AppHeader>
  );
}

function Seccion({
  titulo,
  entradilla,
  children,
}: { titulo: string; entradilla?: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-6 pt-4 animate-in fade-in duration-300">
      <div className="flex flex-col gap-1.5">
        <h2 className="font-sans text-xl font-medium tracking-tight text-white">{titulo}</h2>
        {entradilla && <p className="max-w-2xl font-sans text-sm text-white/60">{entradilla}</p>}
      </div>
      {children}
    </section>
  );
}

function Vacio({ children }: { children: ReactNode }) {
  return (
    <p className="rounded-xl border border-white/10 bg-surface p-5 font-sans text-sm text-white/80">
      {children}
    </p>
  );
}

function Aviso({ children }: { children: ReactNode }) {
  return (
    <p className="max-w-xl border-l-2 border-primary py-2 pl-4 font-sans text-sm text-white/80 bg-primary/5 rounded-r-xl">
      {children}
    </p>
  );
}
