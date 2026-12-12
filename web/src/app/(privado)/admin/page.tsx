import { FilterBar } from '@/components/molecules/FilterBar';
import { AdminHeader } from '@/components/organisms/admin/AdminHeader';
import { UsersTable } from '@/components/organisms/admin/UsersTable';
import { type AdminStats, type AdminUser, bytesLegibles } from '@/lib/admin/admin';
import { AppHeader, colors } from '@praxis/commons';
import { createServerApiClient, loadCurrentUser } from '@praxis/commons/auth';
import type { Metadata } from 'next';

export const metadata: Metadata = { title: 'Cuentas' };

interface PageProps {
  searchParams: Promise<{ q?: string }>;
}

/**
 * Cuentas de la plataforma: totales de la instalación y la lista de cuentas, con
 * búsqueda. El filtro vive en la URL (`?q=`) para que la página siga siendo un
 * Server Component y se pueda compartir.
 *
 * Cada consulta lleva su propio `catch`: que no se puedan leer los totales no
 * tumba la tabla, y un contador que no se pudo leer sale como «—», no como un 0.
 */
export default async function UsersPage({ searchParams }: PageProps) {
  const { q } = await searchParams;
  const { userId } = await loadCurrentUser();
  const busqueda = q?.trim() ?? '';

  const api = createServerApiClient();
  const params = new URLSearchParams();
  if (busqueda) params.set('search', busqueda);

  const [listado, stats] = await Promise.all([
    api.get<{ items: AdminUser[] }>(`/admin/users?${params.toString()}`).catch(() => null),
    api.get<AdminStats>('/admin/stats').catch(() => null),
  ]);
  const items = listado?.items ?? [];

  return (
    <AppHeader title="Administración">
      <div data-tone="dark" className="flex w-full flex-col gap-6 pb-16">
        <AdminHeader
          titulo="Cuentas"
          descripcion="Quién puede entrar y con qué rol. Suspender y dar administración son reversibles."
          cifras={[
            { etiqueta: 'Cuentas', valor: stats?.users ?? null, tono: colors.textPrimary },
            { etiqueta: 'En línea', valor: stats?.online ?? null, tono: colors.success },
            { etiqueta: 'Organizaciones', valor: stats?.organizations ?? null, tono: colors.textPrimary },
            { etiqueta: 'Proyectos', valor: stats?.projects ?? null, tono: colors.textPrimary },
            { etiqueta: 'Tareas', valor: stats?.tasks ?? null, tono: colors.textPrimary },
            { etiqueta: 'Documentos', valor: stats?.documents ?? null, tono: colors.textPrimary },
          ]}
        />
        {stats && (
          <p className="font-sans text-xs text-white/50">
            Base de datos: {bytesLegibles(stats.databaseBytes)} · {stats.messages} mensajes
          </p>
        )}

        <FilterBar
          basePath="/"
          busqueda={busqueda}
          placeholder="Nombre o correo"
          total={items.length}
          nombreSingular="cuenta"
          nombrePlural="cuentas"
        />

        {listado === null ? (
          <p className="rounded-xl border border-white/10 bg-surface px-6 py-16 text-center font-sans text-sm text-error">
            No se pudieron cargar las cuentas. Vuelve a intentarlo.
          </p>
        ) : items.length === 0 ? (
          <p className="rounded-xl border border-white/10 bg-surface px-6 py-16 text-center font-sans text-sm text-white/50">
            {busqueda ? 'Ninguna cuenta encaja con lo que buscas.' : 'Todavía no hay cuentas.'}
          </p>
        ) : (
          <UsersTable usuarios={items} miId={userId} />
        )}
      </div>
    </AppHeader>
  );
}
