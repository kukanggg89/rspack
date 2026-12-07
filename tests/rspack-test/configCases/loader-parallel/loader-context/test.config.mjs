import { join } from 'node:path';

export default {
  validate(stats) {
    const { logging } = stats.stats[0].compilation;
    const origin = `parallel-loader|${join(import.meta.dirname, 'resource.js')}`;
    const entries = logging.get(origin);
    expect(entries).toEqual(
      expect.arrayContaining([
        expect.objectContaining({ type: 'clear', args: undefined }),
        expect.objectContaining({
          type: 'info',
          args: ['loader context APIs are available'],
        }),
      ]),
    );
    const timers = entries.filter((entry) => entry.type === 'time');
    expect(timers.map((entry) => entry.args[0])).toEqual(['work', 'work']);
    for (const timer of timers) {
      expect(typeof timer.args[1]).toBe('number');
      expect(typeof timer.args[2]).toBe('number');
    }

    const childEntries = logging.get(`${origin}/child`);
    expect(childEntries).toHaveLength(1);
    expect(childEntries[0]).toMatchObject({
      type: 'info',
      args: ['child log', 'via-hook'],
    });
    expect(logging.has(`${origin}/blocked`)).toBe(false);
  },
};
