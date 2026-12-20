-- PubChem lists Al and Ca as "Ancient" because their compounds (alum, lime) were used long ago;
-- the elements were first isolated in 1825 and 1808. Fresh databases get the same values from the bundled CSV.
UPDATE elements SET year_discovered = '1825' WHERE symbol = 'Al' AND year_discovered = 'Ancient';
UPDATE elements SET year_discovered = '1808' WHERE symbol = 'Ca' AND year_discovered = 'Ancient';
