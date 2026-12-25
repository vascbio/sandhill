# Independent simulations with synthetic normal observations. Run at repo root.
source("crates/daemon/assets/quick/stats.R")
set.seed(1845)
panel <- replicate(10000,{
  x <- matrix(rnorm(38*2),38) %*% chol(matrix(c(1,.5,.5,1),2))
  p <- apply(x,2,function(z) t.test(z[1:19],z[20:38]+1)$p.value)
  p.adjust(p,"holm")<.05
})
membrane <- replicate(3000,{
  block <- rep(as.character(1:10),2)
  value <- rep(rnorm(10),2)+rep(0:1,each=10)+rnorm(20,sd=sqrt(.5))
  v <- list(value=value,block=block,group=rep(c("A","B"),each=10),sample=as.character(1:20))
  design <- list(groups=c("A","B"),control="A",compare="control",pairs=list(list("A","B")),
                 one_row_is="experiment",test="anova")
  fit <- sandhill_stats$compare_groups(v,design)
  stopifnot(isTRUE(fit$can_test))
  fit$comparisons$p_adjusted[1]<.05
})
print(c(rowMeans(panel),mean(membrane)))
stopifnot(all(abs(rowMeans(panel)-.819)<.025),abs(mean(membrane)-.8031)<.04)
