import { FilterBar } from '@/components/molecules/FilterBar';
import { AdminHeader } from '@/components/organisms/admin/AdminHeader';
import { OrganizationsTable } from '@/components/organisms/admin/OrganizationsTable';
import type { AdminOrganization } from '@/lib/admin/admin';
import { AppHeader } from '@praxis/commons';
import { createServerApiClient } from '@praxis/commons/auth';
import type { Metadata } from 'next';

export const metadata: Metadata = { title: 'Organizaciones' };

interface PageProps {
  searchParams: Promise<{ q?: string }>;
}

/** Las organizaciones de toda la instalación, no las del usuario. */
export default async function OrganizationsPage({ searchParams }: PageProps) {
  const { q } = await searchParams;
  const busqueda = q?.trim() ?? '';
  const params = new URLSearchParams();
  if (busqueda) params.set('search', busqueda);

  const listado = await createServerApiClient()
    .get<{ items: AdminOrganization[] }>(`/admin/organizations?${params.toString()}`)
    .catch(() => null);
  const items = listado?.items ?? [];

  return (
    <AppHeader title="Administración">
      <div data-tone="dark" className="flex w-full flex-col gap-6 pb-16">
        <AdminHeader
          titulo="Organizaciones"
          descripcion="Todas las organizaciones de la instalación, con sus miembros y proyectos."
        />

        <FilterBar
          basePath="/organizations"
          busqueda={busqueda}
          placeholder="Nombre de la organización"
          total={items.length}
          nombreSingular="organización"
          nombrePlural="organizaciones"
        />

        {listado === null ? (
          <p className="rounded-xl border border-white/10 bg-surface px-6 py-16 text-center font-sans text-sm text-error">
            No se pudieron cargar las organizaciones. Vuelve a intentarlo.
          </p>
        ) : items.length === 0 ? (
          <p className="rounded-xl border border-white/10 bg-surface px-6 py-16 text-center font-sans text-sm text-white/50">
            {busqueda ? 'Ninguna organización encaja con lo que buscas.' : 'Todavía no hay organizaciones.'}
          </p>
        ) : (
          <OrganizationsTable organizaciones={items} />
        )}
      </div>
    </AppHeader>
  );
}
