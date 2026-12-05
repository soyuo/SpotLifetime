import { QueryClient } from "@tanstack/react-query";

export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 5 * 60 * 1000,
        gcTime: 30 * 60 * 1000,
      },
    },
  });
}

export const queryClient = createQueryClient();

export function invalidateLocalData(client: QueryClient): Promise<void> {
  return client.invalidateQueries();
}
