import Link from 'next/link';

export interface DestinoDeLectura {
  href: string;
  etiqueta: string;
  /** Qué destino es el de esta página. */
  activo: boolean;
}

/**
 * El selector común de las tres páginas de lectura —Ayuda, Términos y Privacidad—.
 *
 * Una fila de pastillas encima del contenido, en vez de un riel lateral con
 * cada documento repetido: así se pasa de una a otra sin que la lectura pierda
 * ancho, y se ve igual en las tres.
 */
export function SelectorDeLectura({ destinos }: { destinos: DestinoDeLectura[] }) {
  return (
    <nav
      aria-label="Ayuda y documentos legales"
      className="mb-8 flex w-fit max-w-full flex-wrap gap-1 rounded-lg bg-surface-2 p-1"
    >
      {destinos.map((d) => (
        <Link
          key={d.href}
          href={d.href}
          aria-current={d.activo ? 'page' : undefined}
          className={`rounded-md px-3 py-1.5 font-sans text-[13px] transition-colors ${
            d.activo
              ? 'bg-surface-3 font-semibold text-text-primary'
              : 'text-text-secondary hover:text-text-primary'
          }`}
        >
          {d.etiqueta}
        </Link>
      ))}
    </nav>
  );
}
