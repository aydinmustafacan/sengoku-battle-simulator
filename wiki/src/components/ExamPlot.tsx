import type { Exam } from '../data/results';
import { generalName, round } from '../format';
import { IntervalPlot, intervalTable } from './IntervalPlot';
import { Panel } from './Panel';
import type { RulesUsed } from '../data/reports';

interface ExamPlotProps {
  exam: Exam;
  title: string;
  note: string;
  rules: RulesUsed;
  domain: [number, number];
}

/** An exam's marks for each situation, with the lesson that the situation tests. */
export function ExamPlot({ exam, title, note, rules, domain }: ExamPlotProps) {
  const plot = {
    rows: [
      ...exam.marks.map((m) => ({ label: m.situation[0]!.toUpperCase() + m.situation.slice(1), note: m.lesson, points: m.marks.map((p) => ({ value: p.mark, ci: p.ci })) })),
      { label: 'Average', points: exam.mean.map((p) => ({ value: p.mark, ci: p.ci })) },
    ],
    series: exam.generals.map(generalName),
    format: (v: number) => round(v).replace('-', '−'),
  };
  return (
    <Panel title={title} note={note} rules={rules} table={intervalTable('Situation', plot)}>
      <IntervalPlot {...plot} domain={domain} ticks={[-100, 0, 100, 200, 300].filter((t) => t >= domain[0] && t <= domain[1])} reference={{ value: 100, label: 'As good as the expert' }} />
    </Panel>
  );
}
