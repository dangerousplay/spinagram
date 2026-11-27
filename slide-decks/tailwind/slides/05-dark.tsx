// The `dark` class on the root switches every dark: variant (class-based dark mode).
export default () => (
  <div className="dark w-[1920px] h-[1080px] px-20 py-16 flex flex-col justify-center gap-8 font-sans bg-slate-50 text-slate-900 dark:bg-slate-900 dark:text-slate-100">
    <h1 className="text-5xl font-bold">Dark mode check</h1>
    <div className="rounded-2xl border border-slate-200 bg-white p-8 shadow-sm dark:bg-slate-800 dark:border-slate-700 max-w-[1200px] flex flex-col gap-4">
      <div className="text-lg text-slate-600 dark:text-slate-300">Median lead time</div>
      <div className="text-6xl font-bold tracking-tight">4.2 days</div>
      <span className="inline-block rounded-full bg-blue-100 px-4 py-2 text-base font-semibold text-blue-800 w-fit dark:bg-blue-900 dark:text-blue-100">-18% vs last quarter</span>
    </div>
  </div>
);
