import type { ReactNode } from 'react';
import { type DestinoDeLectura, SelectorDeLectura } from './SelectorDeLectura';

/**
 * El marco **único** de las tres páginas de lectura —Ayuda, Términos y Privacidad—.
 *
 * Mismo selector arriba, mismo riel a la izquierda y misma columna de lectura a
 * la derecha. Lo único que cambia entre páginas es lo que va en el riel (el
 * índice de la ayuda o las secciones del texto legal) y el contenido: el marco
 * no se toca por página, para que las tres se vean y se muevan igual.
 *
 * En pantallas estrechas el riel se pliega en un desplegable sobre el contenido.
 */
export function MarcoDeLectura({
  destinos,
  tituloDelRiel,
  riel,
  children,
}: {
  destinos: DestinoDeLectura[];
  /** Cómo se llama el desplegable del riel en pantallas estrechas. */
  tituloDelRiel: string;
  riel: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="mx-auto w-full max-w-6xl">
      <SelectorDeLectura destinos={destinos} />
      <div className="grid gap-10 lg:grid-cols-[15rem_minmax(0,1fr)]">
        <details className="rounded-xl border border-border p-3 lg:hidden">
          <summary className="cursor-pointer font-sans text-[13px] font-semibold text-text-primary">
            {tituloDelRiel}
          </summary>
          <div className="mt-3">{riel}</div>
        </details>

        <aside className="hidden lg:block">
          <div className="sticky top-6 max-h-[calc(100dvh-3rem)] overflow-y-auto scrollbar-none pr-2">
            {riel}
          </div>
        </aside>

        <div className="min-w-0 max-w-3xl">{children}</div>
      </div>
    </div>
  );
}
